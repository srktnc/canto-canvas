//! Replayable, device-independent drawing commands for static portions of a view.
use super::{Align, Canvas, Color, Paint, Rect};
use std::sync::{
    Arc, OnceLock,
    atomic::{AtomicU64, Ordering},
};

#[derive(Clone)]
enum Op {
    Fill(Rect, f32, Color),
    Label(Rect, String, f32, Color, Align),
    Image(Rect, String, f32),
    Clip(Rect, DisplayList),
}
#[derive(Clone)]
enum Prepared {
    Fills(u64),
    Labels(Arc<LabelRun>),
    General,
}

struct LabelRun {
    prefix: usize,
    face: femtovg::FontId,
    owner: std::sync::Weak<()>,
    scale: f32,
    size: f32,
    spans: Vec<(Color, std::ops::Range<usize>)>,
    coords: Vec<i16>,
    glyphs: Vec<femtovg::PositionedGlyph>,
}

/// Commands own their text and refer to registered images by name. Record once
/// and replay on any canvas with the same resources, including after a resize.
#[derive(Clone, Default)]
pub struct DisplayList {
    items: Vec<Op>,
    // Clones can share a key until one of the lists changes.
    prepared: OnceLock<Prepared>,
}
impl DisplayList {
    /// Build independent parts of a scene on up to four workers. Commands
    /// remain in input order and no GPU objects cross a worker boundary.
    pub fn record<T: Sync>(items: &[T], draw: impl Fn(&T, &mut Self) + Sync) -> Self {
        let mut result = Self::default();
        let serial = |chunk: &[T]| {
            let mut part = Self::default();
            part.items.reserve(chunk.len());
            for item in chunk {
                draw(item, &mut part);
            }
            part
        };
        if cfg!(target_arch = "wasm32") || items.len() < 1024 {
            return serial(items);
        }
        let workers = std::thread::available_parallelism()
            .map_or(1, usize::from)
            .min(4);
        if workers == 1 {
            return serial(items);
        }
        std::thread::scope(|scope| {
            let jobs: Vec<_> = items
                .chunks(items.len().div_ceil(workers))
                .map(|chunk| {
                    let record = &serial;
                    scope.spawn(move || record(chunk))
                })
                .collect();
            result.items.reserve(items.len());
            for job in jobs {
                result
                    .items
                    .append(&mut job.join().expect("display list worker").items);
            }
        });
        result
    }

    pub fn clear(&mut self) {
        self.prepared.take();
        self.items.clear();
    }
    pub fn fill(&mut self, r: Rect, radius: f32, color: Color) {
        self.prepared.take();
        self.items.push(Op::Fill(r, radius, color))
    }
    pub fn label(
        &mut self,
        r: Rect,
        value: impl Into<String>,
        size: f32,
        color: Color,
        align: Align,
    ) {
        self.prepared.take();
        self.items
            .push(Op::Label(r, value.into(), size, color, align))
    }
    pub fn image(&mut self, r: Rect, name: impl Into<String>, opacity: f32) {
        self.prepared.take();
        self.items.push(Op::Image(r, name.into(), opacity))
    }
    pub fn clip(&mut self, r: Rect, children: DisplayList) {
        self.prepared.take();
        self.items.push(Op::Clip(r, children))
    }
    /// Remove fully covered fills behind a later opaque, square-cornered
    /// rectangle. Only call for normal source-over replay at unit scale or
    /// larger. A two-pixel inset protects antialiased edges. Text can overhang
    /// its layout box, so it is never removed. Call once after recording.
    pub fn prune_occluded(&mut self) -> usize {
        self.prepared.take();
        let mut removed = 0;
        // Bound work even when every item is opaque. Covers are local to
        // this clip and never merged across potentially unpainted gaps.
        let mut covers = [Rect::new(0., 0., 0., 0.); 8];
        let mut count = 0;
        self.items.reverse();
        self.items.retain_mut(|op| {
            match op {
                Op::Fill(r, radius, ink) => {
                    if r.w > 0.
                        && r.h > 0.
                        && covers[..count.min(covers.len())].iter().any(|c| {
                            r.x >= c.x
                                && r.y >= c.y
                                && r.x + r.w <= c.x + c.w
                                && r.y + r.h <= c.y + c.h
                        })
                    {
                        removed += 1;
                        return false;
                    }
                    if *radius == 0. && ink.a == 1. && r.w > 4. && r.h > 4. {
                        covers[count % covers.len()] = r.inset(2.);
                        count += 1;
                    }
                }
                Op::Clip(_, children) => removed += children.prune_occluded(),
                _ => (),
            }
            true
        });
        self.items.reverse();
        removed
    }
    fn prepare(&self, c: &Canvas) -> Prepared {
        static NEXT: AtomicU64 = AtomicU64::new(1);
        if self.items.iter().all(|op| {
            matches!(op, Op::Fill(r, radius, _)
            if r.w > 0. && r.h > 0. && *radius >= 0. && *radius <= r.w.min(r.h)*0.5)
        }) {
            return Prepared::Fills(NEXT.fetch_add(1, Ordering::Relaxed));
        }
        let prefix = self
            .items
            .iter()
            .take_while(|op| matches!(op, Op::Fill(..)))
            .count();
        let labels = &self.items[prefix..];
        let Some(Op::Label(_, _, size, color, _)) = labels.first() else {
            return Prepared::General;
        };
        let scale = c.frame.as_ref().unwrap().scale;
        let (size, color) = (*size, *color);
        // Cache only a leading fill group followed by same-size labels in contiguous color runs.
        // A custom fixed face has no axis coordinates. IDs are canvas-local.
        if labels.len() < 16
            || size * scale > 90.
            || !labels
                .iter()
                .all(|op| matches!(op,Op::Label(_,_,s,_,_) if *s==size))
            || (c.sans != c.builtin_sans
                && !c
                    .vg
                    .font_variation_axes(c.sans)
                    .is_ok_and(|axes| axes.is_empty()))
        {
            return Prepared::General;
        }
        let mut paint = c.font(color, size, 500., false);
        paint.set_text_baseline(super::Baseline::Middle);
        let mut glyphs = Vec::new();
        let mut spans: Vec<(Color, std::ops::Range<usize>)> = Vec::new();
        for item in labels {
            let Op::Label(r, value, _, ink, align) = item else {
                unreachable!()
            };
            paint.set_text_align(*align);
            let (cx, cy) = r.center();
            let x = match align {
                Align::Left => r.x,
                Align::Center => cx,
                Align::Right => r.x + r.w,
            };
            let Ok(layout) = c.vg.measure_text(x, cy, value, &paint) else {
                return Prepared::General;
            };
            let begin = glyphs.len();
            for g in layout.glyphs.into_iter().filter(|g| !g.c.is_control()) {
                if g.font_id != c.sans || g.glyph_id == 0 || glyphs.len() >= 16384 {
                    return Prepared::General;
                }
                glyphs.push(femtovg::PositionedGlyph {
                    x: g.x,
                    y: g.y,
                    glyph_id: g.glyph_id,
                });
            }
            if begin != glyphs.len() {
                if let Some((prev, range)) = spans.last_mut()
                    && prev == ink
                {
                    range.end = glyphs.len();
                } else {
                    spans.push((*ink, begin..glyphs.len()));
                }
            }
        }
        if glyphs.is_empty() {
            return Prepared::General;
        }
        // Match the variable weight used by Canvas::font for display labels.
        use rustybuzz::ttf_parser::{Face, Tag};
        let mut face = Face::parse(super::SANS_FONT, 0).expect("bundled sans");
        face.set_variation(Tag::from_bytes(b"wght"), 500.);
        let coords = if c.sans == c.builtin_sans {
            face.variation_coordinates()
                .iter()
                .map(|v| v.get())
                .collect()
        } else {
            Vec::new()
        };
        Prepared::Labels(Arc::new(LabelRun {
            prefix,
            face: c.sans,
            owner: Arc::downgrade(&c.identity),
            scale,
            size,
            spans,
            coords,
            glyphs,
        }))
    }

    /// Return an error before drawing if any referenced image is missing.
    pub fn replay(&self, c: &mut Canvas) -> Result<(), String> {
        if self.items.len() >= 16 && c.can_batch() && c.boxes.is_empty() {
            let prepared = self.prepared.get_or_init(|| self.prepare(c));
            if let Prepared::Labels(run) = prepared
                && c.sans == run.face
                && run.owner.ptr_eq(&Arc::downgrade(&c.identity))
                && run.scale == c.frame.as_ref().unwrap().scale
            {
                if run.prefix > 0 {
                    Self::paint_items(&self.items[..run.prefix], c);
                }
                for (color, range) in &run.spans {
                    let paint = c.font(*color, run.size, 500., false);
                    c.vg.fill_glyph_run(
                        c.sans,
                        &run.coords,
                        run.glyphs[range.clone()].iter().cloned(),
                        &paint,
                    )
                    .expect("text rendering");
                }
                return Ok(());
            }
            if let Prepared::Fills(id) = *prepared {
                // Remember only the last transient run. Other box submissions
                // invalidate this key before changing or evicting its storage.
                let f = c.frame.as_ref().unwrap();
                let signature = (
                    id,
                    f.target.width(),
                    f.target.height(),
                    f.scale.to_bits(),
                    f.target.format(),
                );
                if c.last_fill == Some(signature) {
                    c.draw_group(self.items.len(), [0., 0.], true);
                } else {
                    c.boxes.reserve_instances(self.items.len());
                    for op in &self.items {
                        let pushed = push_fill(c, op);
                        debug_assert!(pushed);
                    }
                    c.submit_boxes();
                    c.last_fill = Some(signature);
                }
                return Ok(());
            }
        }
        self.validate(c)?;
        self.paint(c);
        Ok(())
    }
    #[doc(hidden)]
    pub fn validate(&self, c: &Canvas) -> Result<(), String> {
        for item in &self.items {
            match item {
                Op::Image(_, name, _) if c.image(name).is_none() => {
                    return Err(format!("unregistered image {name}"));
                }
                Op::Clip(_, sub) => sub.validate(c)?,
                _ => (),
            }
        }
        Ok(())
    }
    #[doc(hidden)]
    pub fn paint(&self, c: &mut Canvas) {
        Self::paint_items(&self.items, c);
    }
    fn paint_items(mut items: &[Op], c: &mut Canvas) {
        // Only enable at the frame root. Recursive clips mark the vector
        // context touched. Never cross a label, image or clip in one draw.
        let batch = c.can_batch();

        while let Some((item, tail)) = items.split_first() {
            if batch && items.len() >= 16 && matches!(item, Op::Fill(..)) {
                let count = items.iter().take_while(|op| push_fill(c, op)).count();
                if count > 0 {
                    if !c.submit_boxes() {
                        for op in &items[..count] {
                            if let Op::Fill(r, radius, ink) = op {
                                c.rect(*r, *radius, &Paint::color(*ink))
                            }
                        }
                    }
                    items = &items[count..];
                    continue;
                }
            }
            items = tail;
            match item {
                Op::Fill(r, radius, color) => c.rect(*r, *radius, &Paint::color(*color)),
                Op::Label(r, value, size, color, align) => {
                    c.text(*r, value, c.font(*color, *size, 500., false), *align)
                }
                Op::Image(r, name, alpha) => blit(c, c.image(name).unwrap(), *r, *alpha),
                Op::Clip(r, sub) => {
                    c.vg.save();
                    c.vg.intersect_scissor(r.x, r.y, r.w, r.h);
                    sub.paint(c);
                    c.vg.restore();
                }
            }
        }
    }
}
fn push_fill(c: &mut Canvas, op: &Op) -> bool {
    let Op::Fill(rect, radius, fill) = *op else {
        return false;
    };
    radius >= 0.
        && radius <= rect.w.min(rect.h) * 0.5
        && c.push_box(
            super::SolidBox {
                rect,
                radius,
                fill,
                stroke: Color::rgba(0, 0, 0, 0),
                width: 0.,
            },
            femtovg::Transform2D::identity(),
        )
}

#[doc(hidden)]
pub fn blit(c: &mut Canvas, image: femtovg::ImageId, r: Rect, opacity: f32) {
    if opacity > 0. && r.w > 0. && r.h > 0. {
        c.rect(
            r,
            0.,
            &Paint::image(image, r.x, r.y, r.w, r.h, 0., opacity.min(1.)),
        );
    }
}
#[test]
#[ignore = "requires a GPU"]
fn clips_restore_and_missing_images_are_atomic() {
    use canto_gpu::{Gpu, read_rgba};
    let (gpu, _) = Gpu::new(&wgpu::Instance::default(), None);
    let mut c = Canvas::new(&gpu);
    let target = crate::viewport(&gpu, &mut c, "test", 48, 24).unwrap();
    let mut list = DisplayList::default();
    let mut clipped = DisplayList::default();
    clipped.fill(Rect::new(0., 0., 48., 24.), 0., Color::white());
    list.clip(Rect::new(0., 0., 12., 24.), clipped);
    list.fill(Rect::new(24., 0., 12., 24.), 0., Color::rgb(255, 0, 0));
    let mut invalid = list.clone();
    invalid.image(Rect::new(0., 0., 10., 10.), "missing", 1.);
    c.frame(&gpu, &target, 1., |c, _| {
        assert!(invalid.replay(c).is_err())
    });
    assert_eq!(read_rgba(&gpu, &target).unwrap()[8 * 4], 0);
    c.frame(&gpu, &target, 1., |c, _| list.replay(c).unwrap());
    let bytes = read_rgba(&gpu, &target).unwrap();
    assert_eq!((bytes[8 * 4], bytes[18 * 4], bytes[30 * 4]), (255, 0, 255));
}

#[test]
fn occlusion_respects_rounding_opacity_and_edges() {
    for (radius, alpha, expected) in [(0., 255, 1), (1., 255, 0), (0., 254, 0)] {
        let mut list = DisplayList::default();
        list.fill(Rect::new(4., 4., 12., 12.), 1., Color::white());
        list.fill(Rect::new(0., 0., 40., 40.), 1., Color::white());
        list.fill(
            Rect::new(0., 0., 40., 40.),
            radius,
            Color::rgba(20, 10, 80, alpha),
        );
        assert_eq!(list.prune_occluded(), expected);
        assert_eq!(list.prune_occluded(), 0);
    }
}

#[test]
#[ignore = "requires a GPU"]
fn batches_preserve_order_and_clip_boundaries() {
    use canto_gpu::{Gpu, read_rgba};
    let (gpu, _) = Gpu::new(&wgpu::Instance::default(), None);
    let mut c = Canvas::new(&gpu);
    let target = crate::viewport(&gpu, &mut c, "ordering", 64, 32).unwrap();
    let mut list = DisplayList::default();
    let mut clipped = DisplayList::default();
    for _ in 0..16 {
        list.fill(Rect::new(0., 0., 64., 32.), 0., Color::white());
        clipped.fill(Rect::new(0., 0., 64., 32.), 0., Color::rgb(0, 255, 0));
    }
    list.clip(Rect::new(0., 0., 20., 32.), clipped);
    for _ in 0..16 {
        list.fill(Rect::new(10., 0., 20., 32.), 0., Color::rgb(255, 0, 0))
    }
    c.frame(&gpu, &target, 1., |c, _| list.replay(c).unwrap());
    assert_eq!(c.batch_stats().draws, 2);
    let bytes = read_rgba(&gpu, &target).unwrap();
    for (x, col) in [(5, [0, 255, 0]), (15, [255, 0, 0]), (35, [255, 255, 255])] {
        assert_eq!(bytes[4 * (64 * 8 + x)..4 * (64 * 8 + x) + 3], col)
    }
}

#[test]
fn disjoint_occluders_do_not_cover_the_gap() {
    let mut list = DisplayList::default();
    for x in [4., 24., 44.] {
        list.fill(Rect::new(x, 4., 8., 8.), 0., Color::white());
    }
    for x in [0., 40.] {
        list.fill(Rect::new(x, 0., 20., 20.), 0., Color::white());
    }
    assert_eq!(list.prune_occluded(), 2);
    assert!(matches!(list.items[0],Op::Fill(r,..) if r.x==24.));
}

#[test]
#[ignore = "requires a GPU"]
fn static_fills_reuse_only_matching_content_and_scale() {
    use canto_gpu::{Gpu, read_rgba};
    let (gpu, _) = Gpu::new(&wgpu::Instance::default(), None);
    let mut c = Canvas::new(&gpu);
    let target = crate::viewport(&gpu, &mut c, "reuse", 64, 32).unwrap();
    let mut list = DisplayList::default();
    for i in 0..16 {
        list.fill(Rect::new(i as f32 * 4., 0., 4., 16.), 0., Color::white());
    }
    let mut render = |list: &DisplayList, scale| {
        c.frame(&gpu, &target, scale, |c, _| list.replay(c).unwrap());
        (c.batch_stats().reused, read_rgba(&gpu, &target).unwrap())
    };
    let (first, pixels) = render(&list, 1.);
    assert_eq!(first, 0);
    assert_eq!(render(&list, 1.), (16, pixels.clone()));
    let mut copy = list.clone();
    copy.fill(Rect::new(0., 0., 64., 32.), 0., Color::rgb(200, 0, 0));
    assert_ne!(render(&copy, 1.).1, pixels);
    assert_eq!(render(&list, 1.).1, pixels);
    assert_eq!(render(&list, 2.).0, 0);
    copy.clear();
    copy.image(Rect::new(0., 0., 1., 1.), "missing", 1.);
    assert!(copy.replay(&mut c).is_err());
}

#[test]
#[ignore = "requires a GPU"]
fn prepared_labels_match_vector_reference() {
    use canto_gpu::{Gpu, read_rgba};
    let (gpu, _) = Gpu::new(&wgpu::Instance::default(), None);
    let mut c = Canvas::new(&gpu);
    let target = crate::viewport(&gpu, &mut c, "labels", 540, 800).unwrap();
    let mut list = DisplayList::default();
    for i in 0..16 {
        list.label(
            Rect::new(1.25, i as f32 * 24., 245., 22.),
            ["Inspector • Transform", "Çığ Şehir", "File 123"][i % 3],
            14.,
            Color::rgba(if i < 8 { 220 } else { 80 }, 210, 180, 200),
            [Align::Left, Align::Center, Align::Right][i % 3],
        );
    }
    let mut render = |list: &DisplayList, scale, batching| {
        c.set_batching(batching);
        c.frame(&gpu, &target, scale, |c, _| list.replay(c).unwrap());
        read_rgba(&gpu, &target).unwrap()
    };
    for scale in [1., 1.5, 2.] {
        let mut local = list.clone();
        let expected = render(&local, scale, false);
        assert!(expected.as_chunks::<4>().0.iter().any(|p| p[0] > 0));
        let actual = render(&local, scale, true);
        assert!(matches!(local.prepared.get(), Some(Prepared::Labels(_))));
        assert!(
            expected == actual,
            "scale {scale}, {} bytes differ",
            expected.iter().zip(&actual).filter(|(a, b)| a != b).count()
        );
        assert!(render(&local, scale, true) == expected);
        assert!(render(&local, scale + 0.25, true) == render(&local, scale + 0.25, false));
        local.fill(Rect::new(0., 0., 35., 25.), 0., Color::white());
        assert!(render(&local, scale, true) == render(&local, scale, false));
    }
}

#[test]
#[ignore = "requires a GPU"]
fn mixed_custom_face_stays_canvas_local() {
    use canto_gpu::{Gpu, read_rgba};
    let (gpu, _) = Gpu::new(&wgpu::Instance::default(), None);
    let mut list = DisplayList::default();
    for _ in 0..16 {
        list.fill(Rect::new(0., 0., 200., 400.), 0., Color::hex("123456"));
    }
    for i in 0..16 {
        list.label(
            Rect::new(0., i as f32 * 24., 200., 24.),
            "Test",
            14.,
            Color::white(),
            Align::Center,
        );
    }
    for font in [super::SERIF_FONT, super::SANS_FONT] {
        let mut c = Canvas::new(&gpu);
        let target = crate::viewport(&gpu, &mut c, "mixed", 200, 400).unwrap();
        c.sans = c.cached_font(1, font).unwrap();
        let mut render = |fast| {
            c.frame(&gpu, &target, 1., |c, _| {
                if fast {
                    list.replay(c).unwrap()
                } else {
                    list.paint(c)
                }
            });
            read_rgba(&gpu, &target).unwrap()
        };
        assert!(render(false) == render(true));
        assert!(matches!(list.prepared.get(), Some(Prepared::Labels(_))));
    }
}

#[test]
fn recording_preserves_interleaved_input_order() {
    let inputs: Vec<_> = (0..4097).collect();
    let list = DisplayList::record(&inputs, |&x, list| {
        list.fill(Rect::new(x as f32, 0., 1., 1.), 0., Color::white())
    });
    assert_eq!(list.items.len(), inputs.len());
    for (i, op) in list.items.iter().enumerate() {
        assert!(matches!(op,Op::Fill(r,..) if r.x==i as f32));
    }
}
