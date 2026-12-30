//! System color glyphs. Keep the font across canvases, but never share a GPU handle.
mod layers;
use super::{Canvas, Color, Paint, Rect};
use femtovg::ImageId;
use rustybuzz::{
    BufferFlags, Face, UnicodeBuffer,
    ttf_parser::{GlyphId, RasterImageFormat},
};
use std::sync::OnceLock;
use std::{cell::RefCell, collections::HashMap};
use unicode_properties::{UnicodeEmoji, emoji::EmojiStatus::*};

#[cfg(target_os = "macos")]
fn system_font() -> Option<&'static [u8]> {
    static DATA: OnceLock<Option<memmap2::Mmap>> = OnceLock::new();
    DATA.get_or_init(|| {
        let file = std::fs::File::open("/System/Library/Fonts/Apple Color Emoji.ttc").ok()?;
        // SAFETY: this fixed path is on the read-only macOS system volume.
        // Mapping avoids eagerly copying the entire collection into application RAM.
        unsafe { memmap2::Mmap::map(&file).ok() }
    })
    .as_deref()
}

#[cfg(not(target_os = "macos"))]
fn system_font() -> Option<&'static [u8]> {
    static DATA: OnceLock<Option<Vec<u8>>> = OnceLock::new();
    DATA.get_or_init(|| {
        #[cfg(target_os = "windows")]
        if let Some(root) = std::env::var_os("WINDIR") {
            let path = std::path::PathBuf::from(root)
                .join("Fonts")
                .join("seguiemj.ttf");
            if let Ok(data) = std::fs::read(path) {
                return Some(data);
            }
        }
        [
            "/system/fonts/NotoColorEmoji.ttf",
            "/usr/share/fonts/truetype/noto/NotoColorEmoji.ttf",
            "/usr/share/fonts/noto/NotoColorEmoji.ttf",
            "/usr/share/fonts/google-noto-color-emoji-fonts/NotoColorEmoji.ttf",
            "/usr/local/share/fonts/NotoColorEmoji.ttf",
        ]
        .iter()
        .find_map(|path| std::fs::read(path).ok())
    })
    .as_deref()
}

fn font() -> Option<&'static Face<'static>> {
    static FONT: OnceLock<Option<Face<'static>>> = OnceLock::new();
    FONT.get_or_init(|| Face::from_slice(system_font()?, 0))
        .as_ref()
}

fn presentation(g: &str) -> bool {
    let Some(first) = g.chars().next() else {
        return false;
    };
    if g.contains('\u{fe0e}') {
        return false;
    }
    matches!(
        first.emoji_status(),
        EmojiPresentation
            | EmojiPresentationAndModifierBase
            | EmojiPresentationAndEmojiComponent
            | EmojiPresentationAndModifierAndEmojiComponent
    ) || (first.is_emoji_char()
        && g.chars().any(|c| {
            matches!(
                c,
                '\u{fe0f}' | '\u{20e3}' | '\u{200d}' | '\u{1f3fb}'..='\u{1f3ff}'
            )
        }))
}

fn shape(g: &str) -> Option<GlyphId> {
    let face = font()?;
    let mut input = UnicodeBuffer::new();
    input.push_str(g);
    input.set_flags(BufferFlags::REMOVE_DEFAULT_IGNORABLES);
    let output = rustybuzz::shape(face, &[], input);
    let [info] = output.glyph_infos() else {
        return None;
    };
    let id = GlyphId(info.glyph_id.try_into().ok()?);
    (id.0 != 0
        && (face.is_color_glyph(id)
            || face.glyph_raster_image(id, 32)?.format == RasterImageFormat::PNG))
        .then_some(id)
}

pub fn glyph(g: &str) -> Option<GlyphId> {
    if g.len() > 128 || !presentation(g) {
        return None;
    }
    thread_local! {
        static SHAPED: RefCell<HashMap<String, Option<GlyphId>>> = RefCell::default();
    }
    SHAPED.with_borrow_mut(|cache| {
        if let Some(&id) = cache.get(g) {
            return id;
        }
        let id = shape(g);
        if cache.len() >= 4096 {
            cache.clear();
        }
        cache.insert(g.to_owned(), id);
        id
    })
}

const EDGE: usize = 512;
const MAX_PAGES: usize = 8;

struct Page {
    image: ImageId,
    slots: canto_atlas::GlyphPage,
    used: u64,
}

#[derive(Default)]
pub(crate) struct Cache {
    pages: Vec<Page>,
    cells: HashMap<(GlyphId, u16), (ImageId, femtovg::Quad)>,
    tick: u64,
}

impl Cache {
    // Keep the hottest pages. Do not overwrite any cell referenced by a
    // pending draw: short-lived overflow pages survive through submission.
    pub(crate) fn trim(&mut self, vg: &mut crate::Vectors) {
        if self.pages.len() > MAX_PAGES {
            self.pages
                .sort_unstable_by_key(|page| std::cmp::Reverse(page.used));
            for page in self.pages.drain(MAX_PAGES..) {
                vg.delete_image(page.image);
            }
            self.cells
                .retain(|_, (image, _)| self.pages.iter().any(|p| p.image == *image));
        }
    }

    fn cell(
        &mut self,
        vg: &mut crate::Vectors,
        key: (GlyphId, u16),
        pixels: impl FnOnce() -> Option<resvg::tiny_skia::Pixmap>,
    ) -> Option<(ImageId, femtovg::Quad)> {
        self.tick = self.tick.wrapping_add(1);
        if let Some(&(image, q)) = self.cells.get(&key) {
            self.pages.iter_mut().find(|p| p.image == image)?.used = self.tick;
            return Some((image, q));
        }
        let pixels = pixels()?;
        let (w, h) = (pixels.width() as usize, pixels.height() as usize);
        if w.max(h) > EDGE {
            return None;
        }
        // Leave a transparent texel around each bitmap for linear filtering.
        let edge = EDGE + 2;
        let (page, (x, y)) = if let Some(slot) = self
            .pages
            .iter_mut()
            .rev()
            .find_map(|page| page.slots.add_rect(w + 2, h + 2).map(|xy| (page, xy)))
        {
            slot
        } else {
            let mut slots = canto_atlas::GlyphPage::new(edge, edge);
            let xy = slots.add_rect(w + 2, h + 2)?;
            let image = vg
                .create_image_empty(
                    edge,
                    edge,
                    femtovg::PixelFormat::Rgba8,
                    femtovg::ImageFlags::PREMULTIPLIED,
                )
                .ok()?;
            self.pages.push(Page {
                image,
                slots,
                used: self.tick,
            });
            (self.pages.last_mut()?, xy)
        };
        let raw: &[rgb::RGBA8] = rgb::FromSlice::as_rgba(pixels.data());
        vg.update_image(page.image, imgref::ImgRef::new(raw, w, h), x + 1, y + 1)
            .ok()?;
        page.used = self.tick;
        let q = femtovg::Quad {
            s0: (x + 1) as f32 / edge as f32,
            t0: (y + 1) as f32 / edge as f32,
            s1: (x + w + 1) as f32 / edge as f32,
            t1: (y + h + 1) as f32 / edge as f32,
            ..Default::default()
        };
        self.cells.insert(key, (page.image, q));
        Some((page.image, q))
    }
}

#[derive(Default)]
pub struct Run(femtovg::GlyphDrawCommands);
impl Run {
    pub fn flush(&mut self, c: &mut Canvas, alpha: f32) {
        if !self.0.color_glyphs.is_empty() {
            c.vg.draw_glyph_commands(
                std::mem::take(&mut self.0),
                &Paint::color(Color::rgbaf(1., 1., 1., alpha)),
            );
        }
    }
    pub fn push(&mut self, c: &mut Canvas, id: GlyphId, b: Rect, size: f32) -> Option<()> {
        let px = (size * c.vg.transform().average_scale()).ceil() as u16;
        let face = font()?;
        let image = face.glyph_raster_image(id, px);
        let (strike, width, height) = if let Some(img) = &image {
            (img.pixels_per_em, img.width, img.height)
        } else {
            let edge = px.clamp(16, 256).next_multiple_of(8);
            (edge, edge, edge)
        };
        let (image_id, mut q) = c.emoji.cell(&mut c.vg, (id, strike), || {
            if let Some(image) = image {
                if image.format != RasterImageFormat::PNG || width.max(height) > 512 {
                    return None;
                }
                resvg::tiny_skia::Pixmap::decode_png(image.data).ok()
            } else {
                layers::raster(face, id, strike)
            }
        })?;
        let scale = size / f32::from(width.max(height));
        let (w, h) = (f32::from(width) * scale, f32::from(height) * scale);
        q.x0 = b.x + (size - w) * 0.5;
        q.y0 = b.y + (b.h - h) * 0.5;
        q.x1 = q.x0 + w;
        q.y1 = q.y0 + h;
        let cmds = &mut self.0.color_glyphs;
        if let Some(last) = cmds.last_mut()
            && last.image_id == image_id
        {
            last.quads.push(q)
        } else {
            cmds.push(femtovg::DrawCommand {
                image_id,
                quads: vec![q],
            });
        }
        Some(())
    }
}

pub fn draw(c: &mut Canvas, id: GlyphId, b: Rect, size: f32, alpha: f32) -> Option<()> {
    let mut run = Run::default();
    run.push(c, id, b, size)?;
    run.flush(c, alpha);
    Some(())
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn presentation_honors_variation_selectors() {
        for g in ["©", "1", "#", "❤", "☺︎", "😀︎"] {
            assert!(!presentation(g), "{g}");
        }
        for g in ["❤️", "1️⃣", "🦀", "👩🏽‍💻", "🇹🇷"] {
            assert!(presentation(g), "{g}");
        }
    }

    #[cfg(target_os = "macos")]
    #[test]
    fn apple_shapes_sequences_into_color_bitmaps() {
        for g in ["❤️", "1️⃣", "🦀", "👩🏽‍💻", "🇹🇷"] {
            let id = glyph(g).unwrap_or_else(|| panic!("no color glyph for {g}"));
            let image = font().unwrap().glyph_raster_image(id, 48).unwrap();
            assert!(image.width >= 48);
            resvg::tiny_skia::Pixmap::decode_png(image.data).unwrap();
        }
    }

    #[cfg(target_os = "macos")]
    #[test]
    #[ignore = "requires Metal and Apple Color Emoji"]
    fn adjacent_glyphs_share_texture_and_respect_alpha() {
        let (gpu, _) = canto_gpu::Gpu::new(&wgpu::Instance::default(), None);
        let mut canvas = Canvas::new(&gpu);
        let target = crate::viewport(&gpu, &mut canvas, "emoji", 96, 32).unwrap();
        for _ in 0..2 {
            canvas.transparent_frame(&gpu, &target, 1., |c, _| {
                let mut run = Run::default();
                for (i, s) in ["😀", "🐱", "😀"].into_iter().enumerate() {
                    run.push(
                        c,
                        glyph(s).unwrap(),
                        Rect::new(i as f32 * 32., 0., 32., 32.),
                        32.,
                    )
                    .unwrap();
                }
                assert_eq!(run.0.color_glyphs.len(), 1);
                assert_eq!(run.0.color_glyphs[0].quads.len(), 3);
                assert_eq!(c.emoji.cells.len(), 2);
                run.flush(c, 0.5);
            });
            let data = canto_gpu::read_rgba(&gpu, &target).unwrap();
            let cell = |n: usize| {
                data.as_chunks::<384>()
                    .0
                    .iter()
                    .flat_map(|row| row[n * 128..(n + 1) * 128].iter().copied())
                    .collect::<Vec<_>>()
            };
            assert_eq!(cell(0), cell(2));
            assert_ne!(cell(0), cell(1));
            assert!(
                (126..=129).contains(&cell(0).iter().skip(3).step_by(4).max().copied().unwrap())
            );
        }
        for i in 0..MAX_PAGES + 1 {
            canvas
                .emoji
                .cell(&mut canvas.vg, (GlyphId(i as u16), 512), || {
                    resvg::tiny_skia::Pixmap::new(512, 512)
                })
                .unwrap();
        }
        canvas.emoji.trim(&mut canvas.vg);
        assert_eq!(canvas.emoji.pages.len(), MAX_PAGES);
        assert_eq!(canvas.emoji.cells.len(), MAX_PAGES);
        assert!(!canvas.emoji.cells.contains_key(&(GlyphId(0), 512)));
    }
}
