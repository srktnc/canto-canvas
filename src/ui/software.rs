//! Headless CPU path for solid-color UI and single-line text.
use super::{Element, Ui};
use crate::paint::{Align, Color, Rect};
use resvg::tiny_skia::{FillRule, Paint, Path, PathBuilder, Pixmap, Transform};
use rustybuzz::{
    Face, UnicodeBuffer,
    ttf_parser::{GlyphId, OutlineBuilder},
};
use std::time::Duration;

struct Glyph(PathBuilder);
impl OutlineBuilder for Glyph {
    fn move_to(&mut self, x: f32, y: f32) {
        self.0.move_to(x, y)
    }
    fn line_to(&mut self, x: f32, y: f32) {
        self.0.line_to(x, y)
    }
    fn quad_to(&mut self, a: f32, b: f32, x: f32, y: f32) {
        self.0.quad_to(a, b, x, y)
    }
    fn curve_to(&mut self, a: f32, b: f32, c: f32, d: f32, x: f32, y: f32) {
        self.0.cubic_to(a, b, c, d, x, y)
    }
    fn close(&mut self) {
        self.0.close()
    }
}
fn fill(dst: &mut Pixmap, path: &Path, color: Color, opacity: f32, matrix: Transform) {
    let mut paint = Paint::default();
    let byte = |v: f32| (v * 255.).round() as u8;
    paint.set_color_rgba8(
        byte(color.r),
        byte(color.g),
        byte(color.b),
        byte(color.a * opacity),
    );
    dst.fill_path(path, &paint, FillRule::Winding, matrix, None);
}
fn rounded(r: Rect, radius: f32) -> Option<Path> {
    if r.w <= 0. || r.h <= 0. {
        return None;
    }
    let (x, y, u, v) = (r.x, r.y, r.x + r.w, r.y + r.h);
    let k = radius.clamp(0., r.w.min(r.h) * 0.5);
    let mut b = PathBuilder::new();
    b.move_to(x + k, y);
    b.line_to(u - k, y);
    b.quad_to(u, y, u, y + k);
    b.line_to(u, v - k);
    b.quad_to(u, v, u - k, v);
    b.line_to(x + k, v);
    b.quad_to(x, v, x, v - k);
    b.line_to(x, y + k);
    b.quad_to(x, y, x + k, y);
    b.close();
    b.finish()
}
fn text(dst: &mut Pixmap, e: &Element, m: Transform, opacity: f32, face: &Face<'_>) {
    let mut buf = UnicodeBuffer::new();
    buf.push_str(&e.text);
    buf.guess_segment_properties();
    let line = rustybuzz::shape(face, &[], buf);
    let k = e.style.size / face.units_per_em() as f32;
    let width = line
        .glyph_positions()
        .iter()
        .map(|p| p.x_advance as f32 * k)
        .sum::<f32>();
    let r = e.content;
    let mut x = r.x
        + match e.style.align {
            Align::Center => (r.w - width) * 0.5,
            Align::Right => r.w - width,
            _ => 0.,
        };
    let y = r.center().1 + (face.ascender() as f32 + face.descender() as f32) * k * 0.5;
    for (g, p) in line.glyph_infos().iter().zip(line.glyph_positions()) {
        let mut b = Glyph(PathBuilder::new());
        face.outline_glyph(GlyphId(g.glyph_id as u16), &mut b);
        if let Some(path) = b.0.finish() {
            let local = Transform::from_row(
                k,
                0.,
                0.,
                -k,
                x + p.x_offset as f32 * k,
                y - p.y_offset as f32 * k,
            );
            fill(dst, &path, e.style.color, opacity, m.pre_concat(local));
        }
        x += p.x_advance as f32 * k;
    }
}
impl Ui {
    /// Render a PNG without opening a GPU adapter. Supports solid rounded boxes,
    /// uniform borders and single-line Inter text. Unsupported effects return an error.
    pub fn software_png(
        &mut self,
        width: u32,
        height: u32,
        scale: f32,
        time: Duration,
    ) -> Result<Vec<u8>, String> {
        if width.min(height) == 0
            || u64::from(width) * u64::from(height) > 16_777_216
            || !scale.is_finite()
            || !(0.01..=128.).contains(&scale)
        {
            return Err("invalid CPU viewport".into());
        }
        self.try_layout(width as f32 / scale, height as f32 / scale)?;
        self.update(time.as_secs_f64());
        let mut dst = Pixmap::new(width, height).ok_or("invalid bitmap")?;
        let face =
            Face::from_slice(include_bytes!("../../fonts/inter.ttf"), 0).ok_or("invalid font")?;
        let mut stack = vec![(0, 1.)];
        while let Some((i, parent_alpha)) = stack.pop() {
            let e = &self.elements[i];
            let s = &e.style;
            let alpha = parent_alpha * e.visual.opacity;
            if s.hidden || s.layout.display == taffy::Display::None || alpha <= 0. {
                continue;
            }
            let overflow = s.layout.overflow;
            if matches!(e.tag.as_str(), "Canvas" | "Slider" | "Image")
                || s.vector.is_some()
                || e.text.contains('\n')
                || overflow.x != taffy::Overflow::Visible
                || overflow.y != taffy::Overflow::Visible
            {
                return Err(format!(
                    "CPU renderer cannot draw {}#{} with these styles",
                    e.tag, e.id
                ));
            }
            let [a, b, c, d, x, y] = self.world(i).0.map(|v| v * scale);
            let m = Transform::from_row(a, b, c, d, x, y);
            if let Some(shape) = s.decoration.solid_box(e.bounds, e.visual.bg) {
                if shape.width > 0.
                    && let Some(p) = rounded(e.bounds, shape.radius)
                {
                    fill(&mut dst, &p, shape.stroke, alpha, m);
                }
                if let Some(p) = rounded(e.bounds.inset(shape.width), shape.radius - shape.width) {
                    fill(&mut dst, &p, shape.fill, alpha, m);
                }
            } else if !s.decoration.empty(e.bounds) {
                return Err(format!("unsupported CPU decoration on {}", e.tag));
            }
            if !e.text.is_empty() {
                text(&mut dst, e, m, alpha, &face);
            }
            stack.extend(e.children.iter().rev().map(|&child| (child, alpha)));
        }
        dst.encode_png().map_err(|e| e.to_string())
    }
}
#[test]
fn cpu_output_keeps_alpha_scale_and_shaped_text() {
    let mut ui = Ui::parse(
        "<Box><Text>İstanbul</Text></Box>",
        "Text{width:90px;height:32px;background:#224488;color:white;font-size:16px}",
    )
    .unwrap();
    let png = ui.software_png(220, 84, 2., Duration::ZERO).unwrap();
    let map = Pixmap::decode_png(&png).unwrap();
    assert_eq!(map.pixel(210, 70).unwrap().alpha(), 0);
    assert_eq!(map.pixel(1, 1).unwrap().blue(), 136);
    assert!(map.pixels().iter().any(|p| p.red() > 220));
    assert!(ui.software_png(u32::MAX, 32, 1., Duration::ZERO).is_err());
}
