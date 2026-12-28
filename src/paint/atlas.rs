//! Equal-cell icon atlas. Decode independent images off the rendering thread,
//! copy their edge texels into gutters, then upload once to the host canvas.
use super::{Canvas, Paint, Rect};
use resvg::tiny_skia::Pixmap;

pub struct Atlas {
    image: femtovg::ImageId,
    size: (f32, f32),
    cells: Vec<Rect>,
}

impl Atlas {
    pub fn load(canvas: &mut Canvas, items: &[&[u8]]) -> Result<Self, String> {
        if items.is_empty() || items.len() > 1024 {
            return Err("expected 1–1024 sprite images".into());
        }
        // Borrow payloads during construction only. Full slice equality disambiguates hash collisions.
        let mut indices = std::collections::HashMap::with_capacity(items.len());
        let mut unique = Vec::with_capacity(items.len());
        let mut mapping = Vec::with_capacity(items.len());
        for &item in items {
            if item.len() > 64 * 1024 * 1024 {
                return Err("encoded image exceeds budget".into());
            }
            let index = *indices.entry(item).or_insert_with(|| {
                unique.push(item);
                unique.len() - 1
            });
            mapping.push(index);
        }
        let items = &unique;
        let workers = std::thread::available_parallelism()
            .map_or(1, usize::from)
            .min(4);
        let mut maps = vec![];
        std::thread::scope(|scope| -> Result<(), String> {
            let handles: Vec<_> = items
                .chunks(items.len().div_ceil(workers))
                .map(|chunk| {
                    scope.spawn(move || {
                        chunk
                            .iter()
                            .map(|data| super::decode(data))
                            .collect::<Result<Vec<_>, _>>()
                    })
                })
                .collect();
            for handle in handles {
                maps.extend(handle.join().map_err(|_| "image worker failed")??)
            }
            Ok(())
        })?;
        let cols = (maps.len() as f64).sqrt().ceil() as u32;
        let rows = (maps.len() as u32).div_ceil(cols);
        let cw = maps.iter().map(Pixmap::width).max().unwrap() + 2;
        let ch = maps.iter().map(Pixmap::height).max().unwrap() + 2;
        let w = cw * cols;
        let h = ch * rows;
        if w.max(h) > canvas.device.limits().max_texture_dimension_2d
            || u64::from(w) * u64::from(h) > 16_777_216
        {
            return Err("sprite atlas exceeds texture budget".into());
        }
        let mut page = Pixmap::new(w, h).ok_or("invalid atlas size")?;
        let mut cells = Vec::with_capacity(maps.len());
        for (i, m) in maps.iter().enumerate() {
            let x = i as u32 % cols * cw;
            let y = i as u32 / cols * ch;
            copy_gutter(&mut page, m, x, y);
            cells.push(Rect::new(
                (x + 1) as f32,
                (y + 1) as f32,
                m.width() as f32,
                m.height() as f32,
            ))
        }
        let image = canvas.upload(&page)?;
        Ok(Self {
            image,
            size: (w as f32, h as f32),
            cells: mapping.into_iter().map(|i| cells[i]).collect(),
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

fn copy_gutter(page: &mut Pixmap, m: &Pixmap, x: u32, y: u32) {
    let stride = page.width() as usize;
    let width = m.width() as usize;
    let rows = m.pixels();
    let dst = page.pixels_mut();
    for dy in 0..m.height() + 2 {
        let src = dy.saturating_sub(1).min(m.height() - 1) as usize * width;
        let start = (y + dy) as usize * stride + x as usize;
        dst[start] = rows[src];
        dst[start + 1..start + 1 + width].copy_from_slice(&rows[src..src + width]);
        dst[start + 1 + width] = rows[src + width - 1];
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn gutters_copy_corners_and_preserve_neighbors() {
        let mut page = Pixmap::new(7, 6).unwrap();
        let mut map = Pixmap::new(2, 2).unwrap();
        for (i, p) in map.data_mut().as_chunks_mut::<4>().0.iter_mut().enumerate() {
            p[3] = i as u8 + 1
        }
        copy_gutter(&mut page, &map, 1, 1);
        let rows: Vec<Vec<_>> = page
            .pixels()
            .as_chunks::<7>()
            .0
            .iter()
            .map(|row| row.iter().map(|p| p.alpha()).collect())
            .collect();
        assert_eq!(rows[0], [0; 7]);
        assert_eq!(rows[1], [0, 1, 1, 2, 2, 0, 0]);
        assert_eq!(rows[2], rows[1]);
        assert_eq!(rows[3], [0, 3, 3, 4, 4, 0, 0]);
        assert_eq!(rows[4], rows[3]);
        assert_eq!(rows[5], [0; 7]);
    }

    #[test]
    #[ignore = "requires a GPU"]
    fn svg_duplicates_batch_in_paint_order() {
        let (gpu, _) = crate::window::Gpu::new(&wgpu::Instance::default(), None);
        let mut canvas = Canvas::new(&gpu);
        let target = crate::shader::viewport(&gpu, &mut canvas, "icons", 64, 16).unwrap();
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
        let data = crate::snapshot::read_rgba(&gpu, &target).unwrap();
        let pixel = |i: usize| &data[4 * i..4 * i + 4];
        assert_eq!(pixel(8), [255, 0, 0, 255]);
        assert_eq!(pixel(24), [0, 0, 255, 255]);
        assert_eq!(pixel(40), pixel(8));
        assert_eq!(pixel(56), [0, 0, 0, 255]);
        atlas.release(&mut canvas);
    }
}
