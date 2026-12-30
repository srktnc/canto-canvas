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
