//! System color glyphs. Keep the font across canvases, but never share a GPU handle.
mod layers;
use super::*;
use femtovg::ImageId;
use rustybuzz::{
    BufferFlags, Face, UnicodeBuffer,
    ttf_parser::{GlyphId, RasterImageFormat},
};
use std::sync::OnceLock;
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

pub(super) fn glyph(g: &str) -> Option<GlyphId> {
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

#[derive(Default)]
pub(crate) struct Cache {
    images: HashMap<(GlyphId, u16), (ImageId, u64)>,
    tick: u64,
}

impl Cache {
    // Delete only after submission. Queued vector commands can still reference
    // every image used during the current frame.
    pub(crate) fn trim(&mut self, vg: &mut crate::paint::Vectors) {
        if self.images.len() <= 256 {
            return;
        }
        let mut entries: Vec<_> = self
            .images
            .iter()
            .map(|(&key, &(_, tick))| (tick, key))
            .collect();
        entries.sort_unstable();
        for (_, key) in entries.into_iter().take(self.images.len() - 256) {
            vg.delete_image(self.images.remove(&key).unwrap().0);
        }
    }
}

pub(super) fn draw(c: &mut Canvas, id: GlyphId, b: Rect, size: f32, alpha: f32) -> Option<()> {
    let px = (size * c.vg.transform().average_scale()).ceil() as u16;
    let face = font()?;
    let image = face.glyph_raster_image(id, px);
    let (strike, width, height) = if let Some(img) = &image {
        (img.pixels_per_em, img.width, img.height)
    } else {
        let edge = px.clamp(16, 256).next_multiple_of(8);
        (edge, edge, edge)
    };
    let key = (id, strike);
    c.emoji.tick = c.emoji.tick.wrapping_add(1);
    let (handle, tick) = match c.emoji.images.entry(key) {
        std::collections::hash_map::Entry::Occupied(e) => e.into_mut(),
        std::collections::hash_map::Entry::Vacant(e) => {
            let pixels = if let Some(image) = image {
                if image.format != RasterImageFormat::PNG || width.max(height) > 512 {
                    return None;
                }
                resvg::tiny_skia::Pixmap::decode_png(image.data).ok()?
            } else {
                layers::raster(face, id, strike)?
            };
            let raw: &[rgb::RGBA8] = rgb::FromSlice::as_rgba(pixels.data());
            let handle =
                c.vg.create_image(
                    imgref::ImgRef::new(raw, pixels.width() as usize, pixels.height() as usize),
                    femtovg::ImageFlags::PREMULTIPLIED,
                )
                .ok()?;
            e.insert((handle, 0))
        }
    };
    *tick = c.emoji.tick;
    let scale = size / f32::from(width.max(height));
    let (w, h) = (f32::from(width) * scale, f32::from(height) * scale);
    let r = Rect::new(b.x + (size - w) * 0.5, b.y + (b.h - h) * 0.5, w, h);
    let paint = Paint::image(*handle, r.x, r.y, w, h, 0., alpha);
    c.rect(r, 0., &paint);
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
}
