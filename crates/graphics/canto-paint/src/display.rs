//! Replayable, device-independent drawing commands for static portions of a view.
use super::{Align, Canvas, Color, Paint, Rect};
use std::sync::{
    OnceLock,
    atomic::{AtomicU64, Ordering},
};

#[derive(Clone)]
enum Op {
    Fill(Rect, f32, Color),
    Label(Rect, String, f32, Color, Align),
    Image(Rect, String, f32),
    Clip(Rect, DisplayList),
}
/// Commands own their text and refer to registered images by name. Record once
/// and replay on any canvas with the same resources, including after a resize.
#[derive(Clone, Default)]
pub struct DisplayList {
    items: Vec<Op>,
    // Clones can share a key until one of the lists changes.
    fill_key: OnceLock<Option<u64>>,
}
impl DisplayList {
    pub fn clear(&mut self) {
        self.fill_key.take();
        self.items.clear();
    }
    pub fn fill(&mut self, r: Rect, radius: f32, color: Color) {
        self.fill_key.take();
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
        self.fill_key.take();
        self.items
            .push(Op::Label(r, value.into(), size, color, align))
    }
    pub fn image(&mut self, r: Rect, name: impl Into<String>, opacity: f32) {
        self.fill_key.take();
        self.items.push(Op::Image(r, name.into(), opacity))
    }
    pub fn clip(&mut self, r: Rect, children: DisplayList) {
        self.fill_key.take();
        self.items.push(Op::Clip(r, children))
    }
    /// Remove fully covered fills behind a later opaque, square-cornered
    /// rectangle. Only call for normal source-over replay at unit scale or
    /// larger. A two-pixel inset protects antialiased edges. Text can overhang
    /// its layout box, so it is never removed. Call once after recording.
    pub fn prune_occluded(&mut self) -> usize {
        self.fill_key.take();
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
    /// Return an error before drawing if any referenced image is missing.
    pub fn replay(&self, c: &mut Canvas) -> Result<(), String> {
        if self.items.len() >= 16 && c.can_batch() {
            static NEXT: AtomicU64 = AtomicU64::new(1);
            let key = self.fill_key.get_or_init(|| {
                self.items
                    .iter()
                    .all(|op| {
                        matches!(op, Op::Fill(r, radius, _)
                    if r.w > 0. && r.h > 0. && *radius >= 0. && *radius <= r.w.min(r.h)*0.5)
                    })
                    .then(|| NEXT.fetch_add(1, Ordering::Relaxed))
            });
            if let Some(id) = *key {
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
        // Only enable at the frame root. Recursive clips mark the vector
        // context touched. Never cross a label, image or clip in one draw.
        let batch = c.can_batch();
        let mut items = self.items.as_slice();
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
