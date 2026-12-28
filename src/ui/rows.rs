//! Conservative vertical clipping for retained lists of leaf rows.
use super::{Canvas, Ui, Visual};
use taffy::{Overflow, Position};

impl Ui {
    // Eligible leaf rows have no other transform. The scroll offset lives
    // once on their parent and is applied on demand for drawing and picking.
    pub(super) fn row_translation(&self, i: usize) -> super::Transform2D {
        let (x, y) = self.elements[i].scroll;
        super::Transform2D::translation(-x, -y)
    }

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

#[cfg(test)]
mod tests {
    use super::*;
    use crate::ui::{Action, Pointer};
    use std::time::Duration;
    fn list(extra: &str) -> Ui {
        let xml = format!(
            "<Window><List>{}<Button id='target'>Hello</Button>{}</List></Window>",
            "<Row/>".repeat(30),
            "<Row/>".repeat(69)
        );
        let mut ui=Ui::parse(&xml,&format!("List{{height:100px;overflow:auto}} Row,Button{{height:20px;flex-shrink:0;overflow:hidden;background:red}} .lift{{transform:translateY(-40px);z-index:3}} {extra}")).unwrap();
        ui.try_layout(256., 128.).unwrap();
        ui
    }
    #[test]
    fn smooth_scroll_and_restyle_keep_button_geometry() {
        let mut ui = list("List{scroll-behavior:smooth}");
        assert!(ui.row_lists.contains(&1));
        assert!(ui.scroll(10., 25., 0., 560.));
        ui.update(0.);
        ui.update(0.11);
        assert_eq!(ui.world(32).transform_point(0., 600.).1, 110.);
        ui.update(0.25);
        assert_eq!(ui.inspect_at(8., 44.), Some(32));
        ui.pointer(8., 44., Pointer::Down);
        assert_eq!(
            ui.pointer(8., 44., Pointer::Up),
            Some(Action::Click("target".into()))
        );
        assert!(ui.set_class("target", "lift"));
        ui.try_layout(256., 128.).unwrap();
        assert!(!ui.row_lists.contains(&1));
        assert_eq!(ui.inspect_at(8., 4.), Some(32));
        assert_eq!(ui.inspect_at(8., 25.), Some(31));
    }

    #[test]
    fn direct_mutation_and_incremental_restyle_restore_all_row_matrices() {
        for direct in [true, false] {
            let mut ui = list("");
            assert!(ui.scroll(12., 24., 0., 560.));
            if direct {
                ui.get_mut("target").unwrap().checked = true;
            } else {
                ui.set_inline_style("target", "box-shadow:1px 1px 2px red")
                    .unwrap();
                ui.try_layout(256., 128.).unwrap();
            }
            assert!(!ui.row_lists.contains(&1));
            for i in 2..102 {
                assert_eq!(ui.world(i).transform_point(0., 0.), (0., -560.));
            }
        }
    }

    #[test]
    fn overflowing_and_sticky_rows_use_normal_paint_order() {
        for css in [
            "Button{overflow:visible}",
            "Button{position:sticky;top:0}",
            "Row{transform:translateX(1px)}",
            "Button{outline:2px solid red}",
        ] {
            assert!(!list(css).row_lists.contains(&1), "{css}");
        }
    }

    #[test]
    #[ignore = "requires a GPU"]
    fn partial_rows_match_unculled_paint_at_two_scales() {
        let (g, _) = crate::window::Gpu::new(&wgpu::Instance::default(), None);
        let mut canvas = Canvas::new(&g);
        let mut fast = list("");
        let mut reference = list("");
        reference.row_lists.clear();
        for scale in [1., 2.] {
            let target = crate::shader::Viewport3D::new(
                &g,
                &mut canvas,
                &format!("rows{scale}"),
                [(256. * scale) as u32, (128. * scale) as u32],
            )
            .unwrap();
            for dy in [559.5, 23., -10.25, -600.] {
                let mut render = |ui: &mut Ui| {
                    assert!(ui.scroll(4., 8., 0., dy));
                    canvas.frame(&g, target.texture(), scale, |c, _| {
                        ui.draw_at(c, Duration::ZERO, |_, _| {})
                    });
                    target.read_rgba(&g).unwrap()
                };
                assert!(
                    render(&mut fast) == render(&mut reference),
                    "scale {scale} dy {dy}"
                );
            }
        }
    }
}
