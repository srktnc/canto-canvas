//! Replayable, device-independent drawing commands for static portions of a view.
use super::{Align, Canvas, Color, Paint, Rect};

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
}
impl DisplayList {
    pub fn clear(&mut self) {
        self.items.clear();
    }
    pub fn fill(&mut self, r: Rect, radius: f32, color: Color) {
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
        self.items
            .push(Op::Label(r, value.into(), size, color, align))
    }
    pub fn image(&mut self, r: Rect, name: impl Into<String>, opacity: f32) {
        self.items.push(Op::Image(r, name.into(), opacity))
    }
    pub fn clip(&mut self, r: Rect, children: DisplayList) {
        self.items.push(Op::Clip(r, children))
    }
    /// Remove fully covered fills behind a later opaque, square-cornered
    /// rectangle. Only call for normal source-over replay at unit scale or
    /// larger. A two-pixel inset protects antialiased edges. Text can overhang
    /// its layout box, so it is never removed. Call once after recording.
    pub fn prune_occluded(&mut self) -> usize {
        let mut removed = 0;
        let mut cover: Option<Rect> = None;
        self.items.reverse();
        self.items.retain_mut(|op| {
            match op {
                Op::Fill(r, radius, ink) => {
                    if r.w > 0.
                        && r.h > 0.
                        && cover.is_some_and(|c| {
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
                        cover = Some(r.inset(2.));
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
        self.validate(c)?;
        self.paint(c);
        Ok(())
    }
    pub(super) fn validate(&self, c: &Canvas) -> Result<(), String> {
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
    pub(super) fn paint(&self, c: &mut Canvas) {
        for item in &self.items {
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
pub(super) fn blit(c: &mut Canvas, image: femtovg::ImageId, r: Rect, opacity: f32) {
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
    use crate::{snapshot::read_rgba, window::Gpu};
    let (gpu, _) = Gpu::new(&wgpu::Instance::default(), None);
    let mut c = Canvas::new(&gpu);
    let target = crate::shader::viewport(&gpu, &mut c, "test", 48, 24).unwrap();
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
