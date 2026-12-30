//! Low-level shaping and coverage rasterization for one directional font run.
use crate::Glyph;
use resvg::tiny_skia::{self as sk, PathBuilder};
use rustybuzz::{Face, UnicodeBuffer, ttf_parser::GlyphId};

pub struct OutlineFace<'a>(Face<'a>);
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Placement {
    pub glyph: u16,
    /// Logical UTF-8 cluster offset in the input run.
    pub cluster: usize,
    pub x: f32,
    pub y: f32,
}
#[derive(Clone, Debug)]
pub struct ShapedRun {
    pub glyphs: Vec<Placement>,
    pub advance: f32,
}
pub struct Coverage {
    pub left: i32,
    pub top: i32,
    pub width: u32,
    pub height: u32,
    pub alpha: Vec<u8>,
}
impl<'a> OutlineFace<'a> {
    pub fn parse(data: &'a [u8], index: u32) -> Option<Self> {
        Face::from_slice(data, index).map(Self)
    }
    pub fn supports(&self, c: char) -> bool {
        self.0.as_ref().glyph_index(c).is_some()
    }
    fn scale(&self, px: f32) -> Option<f32> {
        (px.is_finite() && px > 0. && px <= 4096.).then_some(px / self.0.units_per_em() as f32)
    }
    pub fn shape(&self, text: &str, px: f32) -> Option<ShapedRun> {
        self.shape_direction(text, px, None)
    }
    /// Optional direction for a logical slice whose direction is resolved by
    /// the surrounding paragraph, including numbers and neutral punctuation.
    pub fn shape_direction(&self, text: &str, px: f32, rtl: Option<bool>) -> Option<ShapedRun> {
        let scale = self.scale(px)?;
        let mut input = UnicodeBuffer::new();
        input.push_str(text);
        if let Some(rtl) = rtl {
            input.set_direction(if rtl {
                rustybuzz::Direction::RightToLeft
            } else {
                rustybuzz::Direction::LeftToRight
            });
        }
        input.guess_segment_properties();
        let result = rustybuzz::shape(&self.0, &[], input);
        let mut x = 0.;
        let mut glyphs = Vec::with_capacity(result.len());
        for (info, pos) in result.glyph_infos().iter().zip(result.glyph_positions()) {
            glyphs.push(Placement {
                glyph: info.glyph_id.try_into().ok()?,
                cluster: info.cluster as usize,
                x: x + scale * pos.x_offset as f32,
                y: -scale * pos.y_offset as f32,
            });
            x += scale * pos.x_advance as f32;
        }
        Some(ShapedRun { glyphs, advance: x })
    }
    /// Alpha mask relative to the baseline. Spacing glyphs have no outline.
    pub fn coverage(&self, id: u16, px: f32) -> Option<Coverage> {
        let scale = self.scale(px)?;
        let mut outline = Glyph(PathBuilder::new());
        let bounds = self.0.as_ref().outline_glyph(GlyphId(id), &mut outline)?;
        let left = (bounds.x_min as f32 * scale).floor() as i32;
        let top = (-f32::from(bounds.y_max) * scale).floor() as i32;
        let width = ((bounds.x_max as f32 * scale).ceil() as i32 - left).max(0) as u32;
        let height = ((-f32::from(bounds.y_min) * scale).ceil() as i32 - top).max(0) as u32;
        if width.max(height) > 4096 {
            return None;
        }
        let mut map = sk::Pixmap::new(width, height)?;
        let transform =
            sk::Transform::from_row(scale, 0., 0., -scale, -(left as f32), -(top as f32));
        map.fill_path(
            &outline.0.finish()?,
            &sk::Paint::default(),
            sk::FillRule::Winding,
            transform,
            None,
        );
        Some(Coverage {
            left,
            top,
            width,
            height,
            alpha: map.pixels().iter().map(|p| p.alpha()).collect(),
        })
    }
}

/// Experimental three-channel field. Median values above 127 are inside.
/// Curves are approximated with eight segments. The regular atlas uses coverage.
pub struct DistanceField {
    pub left: i32,
    pub top: i32,
    pub width: u32,
    pub height: u32,
    pub rgb: Vec<[u8; 3]>,
}
impl OutlineFace<'_> {
    /// Offline MSDF prototype for small individual outlines. Decline oversized
    /// workloads rather than spending unbounded time on a font file.
    pub fn distance_field(&self, id: u16, px: f32, spread: u8) -> Option<DistanceField> {
        use sk::{PathSegment::*, Point};
        if !(1..=16).contains(&spread) || px > 128. {
            return None;
        }
        let scale = self.scale(px)?;
        let mut outline = Glyph(PathBuilder::new());
        let bounds = self.0.as_ref().outline_glyph(GlyphId(id), &mut outline)?;
        let left = (bounds.x_min as f32 * scale).floor() as i32 - i32::from(spread);
        let top = (-f32::from(bounds.y_max) * scale).floor() as i32 - i32::from(spread);
        let width = ((bounds.x_max as f32 * scale).ceil() as i32 - left + i32::from(spread)) as u32;
        let height =
            ((-f32::from(bounds.y_min) * scale).ceil() as i32 - top + i32::from(spread)) as u32;
        if width.max(height) > 256 {
            return None;
        }
        let point = |p: Point| Point::from_xy(p.x * scale - left as f32, -p.y * scale - top as f32);
        let lerp = |a: Point, b: Point, t: f32| {
            Point::from_xy(a.x + t * (b.x - a.x), a.y + t * (b.y - a.y))
        };
        let mut current = Point::from_xy(0., 0.);
        let mut origin = current;
        let mut edges = Vec::new();
        for (k, part) in outline.0.finish()?.segments().enumerate() {
            let start = current;
            let steps = if matches!(part, QuadTo(..) | CubicTo(..)) {
                8
            } else {
                1
            };
            for i in 1..=steps {
                let t = i as f32 / steps as f32;
                let next = match part {
                    MoveTo(p) => {
                        origin = point(p);
                        current = origin;
                        continue;
                    }
                    LineTo(p) => point(p),
                    Close => origin,
                    QuadTo(b, c) => lerp(lerp(start, point(b), t), lerp(point(b), point(c), t), t),
                    CubicTo(b, c, d) => {
                        let mid = lerp(point(b), point(c), t);
                        lerp(
                            lerp(lerp(start, point(b), t), mid, t),
                            lerp(mid, lerp(point(c), point(d), t), t),
                            t,
                        )
                    }
                };
                if current != next {
                    edges.push((current, next, k % 3));
                }
                current = next;
                if edges.len() > 4096 {
                    return None;
                }
            }
        }
        if edges.is_empty() || edges.len() * (width * height) as usize > 4_000_000 {
            return None;
        }
        let mut rgb = Vec::with_capacity((width * height) as usize);
        for y in 0..height {
            for x in 0..width {
                let p = Point::from_xy(x as f32 + 0.5, y as f32 + 0.5);
                let mut winding = 0;
                let mut distances = [f32::from(spread).powi(2); 3];
                for &(a, b, skip) in &edges {
                    let (dx, dy) = (b.x - a.x, b.y - a.y);
                    let (u, v) = (p.x - a.x, p.y - a.y);
                    if (a.y > p.y) != (b.y > p.y) && u < v * dx / dy {
                        winding += if dy > 0. { 1 } else { -1 };
                    }
                    let t = ((u * dx + v * dy) / (dx * dx + dy * dy)).clamp(0., 1.);
                    let d = (u - t * dx).powi(2) + (v - t * dy).powi(2);
                    for (channel, distance) in distances.iter_mut().enumerate() {
                        if channel != skip {
                            *distance = distance.min(d);
                        }
                    }
                }
                let sign = if winding != 0 { 1. } else { -1. };
                rgb.push(
                    distances.map(|d| {
                        (127.5 + 127.5 * sign * d.sqrt() / f32::from(spread)).round() as u8
                    }),
                );
            }
        }
        Some(DistanceField {
            left,
            top,
            width,
            height,
            rgb,
        })
    }
}

impl OutlineFace<'_> {
    /// Return minimum, default and maximum design values for an OpenType axis.
    pub fn axis(&self, tag: [u8; 4]) -> Option<[f32; 3]> {
        let a = self
            .0
            .as_ref()
            .variation_axes()
            .into_iter()
            .find(|a| a.tag.to_bytes() == tag)?;
        Some([a.min_value, a.def_value, a.max_value])
    }
    /// Set one axis for shaping and outline rasterization together. A cache
    /// takes the configured face by value so it cannot outlive axis changes.
    pub fn with_axis(mut self, tag: [u8; 4], value: f32) -> Result<Self, String> {
        let [min, _, max] = self.axis(tag).ok_or("font axis unavailable")?;
        if !(min..=max).contains(&value) {
            return Err("axis value outside font bounds".into());
        }
        self.0.set_variations(&[rustybuzz::Variation {
            tag: rustybuzz::ttf_parser::Tag::from_bytes(&tag),
            value,
        }]);
        Ok(self)
    }
}
