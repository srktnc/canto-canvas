//! Ordered instances for solid rounded rectangles. A batch never crosses a
//! vector layer, clip, or custom callback.
use super::{Color, Rect};
pub(super) use canto_render::{Boxes, Instance};
use femtovg::Transform2D;
use wgpu::Texture;
#[derive(Clone, Copy)]
pub struct SolidBox {
    pub rect: Rect,
    pub radius: f32,
    pub fill: Color,
    pub stroke: Color,
    pub width: f32,
}
impl SolidBox {
    #[inline(always)]
    pub fn transformed(mut self, m: Transform2D, scale: f32, target: &Texture) -> Option<Instance> {
        let [a, b, c, d, _, _] = m.0;
        let k = a.hypot(b);
        // SDF distances are isotropic. Skew, reflections and nonuniform
        // scaling stay on the vector path.
        if k < 0.0001 || (a - d).abs() > 0.00001 * k || (b + c).abs() > 0.00001 * k {
            return None;
        }
        let r = self.rect;
        if !(r.w > 0. && r.h > 0.) {
            return None;
        }
        let (x, y) = r.center();
        let (x, y) = m.transform_point(x, y);
        let (sx, sy) = (2. / target.width() as f32, -2. / target.height() as f32);
        let unit = k * scale;
        let limit = 0.5 * r.w.min(r.h);
        self.radius = self.radius.min(limit);
        self.width = self.width.min(limit);
        let f = self.fill;
        let s = self.stroke;
        Some(
            [
                x * scale * sx - 1.,
                y * scale * sy + 1.,
                r.w * unit * 0.5,
                r.h * unit * 0.5,
                sx * a / k,
                sy * b / k,
                sx * c / k,
                sy * d / k,
                self.radius * unit,
                self.width * unit,
                f.r * f.a,
                f.g * f.a,
                f.b * f.a,
                f.a,
                s.r * s.a,
                s.g * s.a,
                s.b * s.a,
                s.a,
            ]
            .map(f32::to_ne_bytes),
        )
    }
}
