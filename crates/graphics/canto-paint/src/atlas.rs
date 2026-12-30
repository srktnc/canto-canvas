//! Equal-cell icon atlas. Decode independent images off the rendering thread,
//! copy their edge texels into gutters, then upload once to the host canvas.
use super::{Canvas, Paint, Rect};
use canto_atlas::AtlasPage;

pub struct Atlas {
    image: femtovg::ImageId,
    size: (f32, f32),
    cells: Vec<Rect>,
}

impl Atlas {
    pub fn load(canvas: &mut Canvas, items: &[&[u8]]) -> Result<Self, String> {
        let AtlasPage { pixels, cells } =
            AtlasPage::pack(items, canvas.device.limits().max_texture_dimension_2d)?;
        Ok(Self {
            image: canvas.upload(&pixels)?,
            size: (pixels.width() as f32, pixels.height() as f32),
            cells,
        })
    }
    pub fn paint(&self, i: usize, r: Rect, alpha: f32) -> Option<Paint> {
        let cell = self.cells.get(i)?;
        let (sx, sy) = (r.w / cell.w, r.h / cell.h);
        Some(Paint::image(
            self.image,
            r.x - cell.x * sx,
            r.y - cell.y * sy,
            self.size.0 * sx,
            self.size.1 * sy,
            0.,
            alpha.clamp(0., 1.),
        ))
    }
    /// Draw rectangular sprites in order with one texture and a shared opacity.
    /// The current canvas transform, clipping and global alpha apply. Invalid
    /// input rejects the complete batch before any drawing commands are issued.
    pub fn draw_batch(
        &self,
        canvas: &mut Canvas,
        items: &[(usize, Rect)],
        alpha: f32,
    ) -> Result<(), String> {
        if !alpha.is_finite() {
            return Err("non-finite sprite opacity".into());
        }
        if items.is_empty() {
            return Ok(());
        }
        let mut quads = Vec::with_capacity(items.len());
        for &(i, r) in items {
            let b = self.cells.get(i).ok_or("invalid sprite index")?;
            if !r.x.is_finite()
                || !r.y.is_finite()
                || !(r.x + r.w).is_finite()
                || !(r.y + r.h).is_finite()
                || r.w < 0.
                || r.h < 0.
            {
                return Err("invalid sprite bounds".into());
            }
            quads.push(femtovg::Quad {
                x0: r.x,
                y0: r.y,
                x1: r.x + r.w,
                y1: r.y + r.h,
                s0: b.x / self.size.0,
                t0: b.y / self.size.1,
                s1: (b.x + b.w) / self.size.0,
                t1: (b.y + b.h) / self.size.1,
            });
        }
        canvas.vg.draw_glyph_commands(
            femtovg::GlyphDrawCommands {
                alpha_glyphs: Vec::new(),
                color_glyphs: vec![femtovg::DrawCommand {
                    image_id: self.image,
                    quads,
                }],
            },
            &Paint::color(super::Color::rgbaf(1., 1., 1., alpha.clamp(0., 1.))),
        );
        Ok(())
    }
    /// Release before replacing this atlas on the same canvas. Dropping the
    /// canvas releases all registered images automatically.
    pub fn release(self, canvas: &mut Canvas) {
        canvas.vg.delete_image(self.image)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    #[ignore = "requires a GPU"]
    fn svg_duplicates_batch_in_paint_order() {
        let (gpu, _) = canto_gpu::Gpu::new(&wgpu::Instance::default(), None);
        let mut canvas = Canvas::new(&gpu);
        let target = crate::viewport(&gpu, &mut canvas, "icons", 64, 16).unwrap();
        let red=br#"<svg xmlns="http://www.w3.org/2000/svg" width="8" height="8"><rect width="8" height="8" fill="red"/></svg>"#;
        let blue=br#"<svg xmlns="http://www.w3.org/2000/svg" width="8" height="8"><rect width="8" height="8" fill="blue"/></svg>"#;
        let atlas = Atlas::load(&mut canvas, &[red, blue, red]).unwrap();
        assert_eq!(atlas.size, (20., 10.));
        canvas.frame(&gpu, &target, 1., |c, b| {
            assert!(atlas.draw_batch(c, &[(0, b), (3, b)], 1.).is_err());
            atlas
                .draw_batch(
                    c,
                    &[
                        (0, Rect::new(0., 0., 32., 16.)),
                        (1, Rect::new(16., 0., 16., 16.)),
                        (2, Rect::new(32., 0., 16., 16.)),
                    ],
                    1.,
                )
                .unwrap()
        });
        let data = canto_gpu::read_rgba(&gpu, &target).unwrap();
        let pixel = |i: usize| &data[4 * i..4 * i + 4];
        assert_eq!(pixel(8), [255, 0, 0, 255]);
        assert_eq!(pixel(24), [0, 0, 255, 255]);
        assert_eq!(pixel(40), pixel(8));
        assert_eq!(pixel(56), [0, 0, 0, 255]);
        atlas.release(&mut canvas);
    }
}
