//! Device-independent equal-cell icon atlas with deduplication and one-texel gutters.
use canto_math::Rect;
use resvg::tiny_skia::Pixmap;

/// Premultiplied RGBA page and a source rectangle per input, in input order.
pub struct AtlasPage {
    pub pixels: Pixmap,
    pub cells: Vec<Rect>,
}

impl AtlasPage {
    /// Pack raster and SVG inputs for a target with the supplied texture side limit.
    pub fn pack(items: &[&[u8]], max_side: u32) -> Result<Self, String> {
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
                            .map(|data| canto_image::decode(data))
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
        if w.max(h) > max_side || u64::from(w) * u64::from(h) > 16_777_216 {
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

        Ok(Self {
            pixels: page,
            cells: mapping.into_iter().map(|i| cells[i]).collect(),
        })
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
    fn duplicate_sources_share_a_cell_and_obey_device_limits() {
        let svg = br#"<svg xmlns="http://www.w3.org/2000/svg" width="3" height="2"><rect width="3" height="2" fill="red"/></svg>"#;
        assert!(AtlasPage::pack(&[], 5).is_err());
        assert!(AtlasPage::pack(&[svg], 4).is_err());
        let page = AtlasPage::pack(&[svg, svg], 5).unwrap();
        assert_eq!((page.pixels.width(), page.pixels.height()), (5, 4));
        assert_eq!(page.cells.len(), 2);
        assert_eq!(page.cells[0].x, page.cells[1].x);
        assert_eq!(page.cells[0].y, page.cells[1].y);
    }
}

/// Device-independent glyph page. Uses best fitting horizontal shelves.
/// The caller adds its own filtering gutters and controls page lifetimes.
pub struct GlyphPage {
    width: usize,
    height: usize,
    next_y: usize,
    shelves: Vec<(usize, usize, usize)>,
}
impl GlyphPage {
    pub fn new(width: usize, height: usize) -> Self {
        Self {
            width,
            height,
            next_y: 0,
            shelves: Vec::new(),
        }
    }
    pub fn add_rect(&mut self, w: usize, h: usize) -> Option<(usize, usize)> {
        if w == 0 || h == 0 || w > self.width || h > self.height {
            return None;
        }
        if let Some((x, y, _)) = self
            .shelves
            .iter_mut()
            .filter(|(x, _, height)| *height >= h && *x <= self.width - w)
            .min_by_key(|(_, _, height)| *height)
        {
            let pos = (*x, *y);
            *x += w;
            return Some(pos);
        }
        if self.next_y > self.height - h {
            return None;
        }
        let y = self.next_y;
        self.next_y += h;
        self.shelves.push((w, y, h));
        Some((0, y))
    }
}
#[test]
fn glyph_pages_keep_slots_disjoint_and_reject_exhaustion() {
    let mut page = GlyphPage::new(10, 8);
    assert_eq!(page.add_rect(6, 5), Some((0, 0)));
    assert_eq!(page.add_rect(6, 3), Some((0, 5)));
    assert_eq!(page.add_rect(4, 2), Some((6, 5)));
    assert_eq!(page.add_rect(4, 5), Some((6, 0)));
    assert_eq!(page.add_rect(1, 1), None);
    assert_eq!(page.add_rect(usize::MAX, 1), None);
}
