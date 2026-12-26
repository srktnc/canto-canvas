//! Composite solid COLR/CPAL layers (e.g. Segoe UI Emoji) in font order.
use crate::typography::Glyph;
use resvg::tiny_skia::{FillRule, Paint, PathBuilder, Pixmap, Transform};
use rustybuzz::ttf_parser::{self as ttf, GlyphId, RgbaColor, colr};

#[derive(Default)]
struct Layers {
    current: GlyphId,
    fills: Vec<(GlyphId, RgbaColor)>,
    unsupported: bool,
}

impl colr::Painter<'_> for Layers {
    fn outline_glyph(&mut self, id: GlyphId) {
        self.current = id;
    }
    fn paint(&mut self, paint: colr::Paint<'_>) {
        if let colr::Paint::Solid(color) = paint {
            self.fills.push((self.current, color));
        } else {
            self.unsupported = true;
        }
    }
    // Avoid displaying incomplete glyphs when a COLRv1 paint graph needs
    // gradients, transforms, clipping or nontrivial compositing.
    fn push_clip(&mut self) {
        self.unsupported = true;
    }
    fn push_clip_box(&mut self, _: colr::ClipBox) {
        self.unsupported = true;
    }
    fn pop_clip(&mut self) {}
    fn push_layer(&mut self, _: colr::CompositeMode) {
        self.unsupported = true;
    }
    fn pop_layer(&mut self) {}
    fn push_transform(&mut self, _: ttf::Transform) {
        self.unsupported = true;
    }
    fn pop_transform(&mut self) {}
}

pub(super) fn raster(face: &ttf::Face<'_>, id: GlyphId, size: u16) -> Option<Pixmap> {
    let mut layers = Layers::default();
    face.paint_color_glyph(id, 0, RgbaColor::new(0, 0, 0, 255), &mut layers)?;
    layers.render(face, size)
}

impl Layers {
    fn render(self, face: &ttf::Face<'_>, size: u16) -> Option<Pixmap> {
        if self.unsupported {
            return None;
        }
        let mut paths = Vec::with_capacity(self.fills.len());
        for (id, color) in self.fills {
            let mut glyph = Glyph(PathBuilder::new());
            face.outline_glyph(id, &mut glyph)?;
            paths.push((glyph.0.finish()?, color));
        }
        let mut bounds = paths.first()?.0.bounds();
        for (path, _) in &paths[1..] {
            bounds = bounds.join(&path.bounds())?;
        }
        let edge = f32::from(size);
        let scale = (edge - 2.) / bounds.width().max(bounds.height());
        let x = (edge - scale * bounds.width()) * 0.5 - scale * bounds.left();
        let y = (edge - scale * bounds.height()) * 0.5 + scale * bounds.bottom();
        let matrix = Transform::from_row(scale, 0., 0., -scale, x, y);
        let mut pixels = Pixmap::new(size.into(), size.into())?;
        for (path, color) in paths {
            let mut ink = Paint::default();
            ink.set_color_rgba8(color.red, color.green, color.blue, color.alpha);
            pixels.fill_path(&path, &ink, FillRule::Winding, matrix, None);
        }
        Some(pixels)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn colr_palette_and_outline_order() {
        let face = ttf::Face::parse(include_bytes!("../../../fonts/inter.ttf"), 0).unwrap();
        // One COLR base glyph with two layers, backed by real Inter outlines.
        let mut table = vec![0, 0, 0, 1, 0, 0, 0, 14, 0, 0, 0, 20, 0, 2, 0, 1, 0, 0, 0, 2];
        for (ch, index) in [('O', 0u16), ('I', 1)] {
            table.extend(face.glyph_index(ch).unwrap().0.to_be_bytes());
            table.extend(index.to_be_bytes());
        }
        let palette = ttf::cpal::Table::parse(&[
            0, 0, 0, 2, 0, 1, 0, 2, 0, 0, 0, 14, 0, 0, 0, 0, 255, 255, 255, 0, 0, 255,
        ])
        .unwrap();
        let colr = colr::Table::parse(palette, &table).unwrap();
        let mut layers = Layers::default();
        colr.paint(
            GlyphId(1),
            0,
            &mut layers,
            &[],
            RgbaColor::new(0, 0, 0, 255),
        )
        .unwrap();
        let result = layers.render(&face, 64).unwrap();
        assert!(result.pixels().iter().any(|p| p.red() > 200));
        assert!(result.pixels().iter().any(|p| p.blue() > 200));
    }
}
