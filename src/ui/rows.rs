//! Conservative vertical clipping for retained lists of leaf rows.
use super::{Canvas, Ui, Visual};
use taffy::{Overflow, Position};

impl Ui {
    pub(super) fn ordered_rows(&self, i: usize) -> bool {
        let el = &self.elements[i];
        if el.style.layout.overflow.y != Overflow::Scroll
            || el.children.len() < 64
            || el.style.preserve_depth
            || el.subtree_end != i + 1 + el.children.len()
        {
            return false;
        }
        let start = self.active.partition_point(|&j| j <= i);
        if self.active.get(start).is_some_and(|&j| j < el.subtree_end) {
            return false;
        }
        let mut top = f32::NEG_INFINITY;
        let mut bottom = f32::NEG_INFINITY;
        el.children.iter().all(|&j| {
            let row = &self.elements[j];
            let r = row.bounds;
            if !(r.y >= top && r.y + r.h >= bottom) {
                return false;
            }
            top = r.y;
            bottom = r.y + r.h;
            // Decorations paint before row clipping. Text must be clipped by
            // its own row since it can extend beyond the layout rectangle.
            !matches!(
                row.style.layout.position,
                Position::Fixed | Position::Sticky
            ) && !matches!(
                row.tag.as_str(),
                "Canvas" | "Slider" | "Image" | "Viewport3D"
            ) && row.style.vector.is_none()
                && row.style.decoration.empty(r)
                && (row.text.is_empty() || row.style.layout.overflow.y != Overflow::Visible)
                && row.visual.same_geometry(&Visual::default())
        })
    }

    pub(super) fn visible_rows(&self, i: usize, c: &Canvas) -> &[usize] {
        let el = &self.elements[i];
        let rows = &el.children;
        let [_, b, d, scale, _, _] = c.vg.transform().0;
        if b != 0. || d != 0. || !scale.is_finite() || scale <= 0. {
            return rows;
        }
        // Keep a physical antialiasing fringe on either side of the clip.
        let pad = 2. / scale;
        let y = el.bounds.y + el.scroll.1;
        let start = rows.partition_point(|&j| {
            let r = self.elements[j].bounds;
            r.y + r.h < y - pad
        });
        let count =
            rows[start..].partition_point(|&j| self.elements[j].bounds.y <= y + el.bounds.h + pad);
        &rows[start..start + count]
    }
}
