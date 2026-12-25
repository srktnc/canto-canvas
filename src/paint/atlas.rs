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
            for dy in 0..m.height() + 2 {
                let row = dy.saturating_sub(1).min(m.height() - 1) * m.width();
                for dx in 0..m.width() + 2 {
                    let col = dx.saturating_sub(1).min(m.width() - 1);
                    page.pixels_mut()[((y + dy) * w + x + dx) as usize] =
                        m.pixels()[(row + col) as usize];
                }
            }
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
    /// Release before replacing this atlas on the same canvas. Dropping the
    /// canvas releases all registered images automatically.
    pub fn release(self, canvas: &mut Canvas) {
        canvas.vg.delete_image(self.image)
    }
}
