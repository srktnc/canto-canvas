//! Inspect application-owned values without mirroring them into a second model.
use super::*;
use std::ops::RangeInclusive;

pub struct Property<'a> {
    pub id: u64,
    pub label: &'a str,
    pub field: Field<'a>,
}
pub enum Field<'a> {
    Section(&'a mut bool),
    Toggle(&'a mut bool),
    Integer(&'a mut i32, RangeInclusive<i32>),
    Scalar(&'a mut f32, RangeInclusive<f32>),
    Choice(&'a mut usize, &'a [&'a str]),
    ReadOnly(&'a str),
}
impl Panel<'_> {
    /// Draw a column of independent sections. The callback receives the
    /// ID of every changed field, including section disclosure controls.
    /// Returns the total expanded height, including rows outside the viewport.
    pub fn inspector(
        &mut self,
        area: Rect,
        scroll: f32,
        fields: &mut [Property<'_>],
        mut changed: impl FnMut(u64),
    ) -> f32 {
        let mut height = 0.;
        let mut open = true;
        let label_width = (area.w * 0.42).min(180.);
        for Property { id, label, field } in fields {
            let section = matches!(field, Field::Section(_));
            if !section && !open {
                continue;
            }
            let y = area.y + height - scroll.max(0.);
            height += 36.;
            let visible = area.w >= 120. && y >= area.y && y + 32. <= area.y + area.h;
            if let Field::Section(value) = field {
                if visible && self.accordion(*id, Rect::new(area.x, y, area.w, 32.), label, value) {
                    changed(*id)
                }
                open = **value;
                continue;
            }
            if !visible {
                continue;
            }
            let control = Rect::new(area.x + label_width, y, area.w - label_width, 32.);
            self.label(Rect::new(area.x + 6., y, label_width - 12., 32.), label);
            let edit = match field {
                Field::Section(_) => unreachable!(),
                Field::ReadOnly(text) => {
                    self.text(control, text, self.theme.muted, 13., Align::Left);
                    false
                }
                Field::Toggle(value) => self.switch(
                    *id,
                    Rect {
                        w: 54.,
                        h: 26.,
                        y: y + 3.,
                        ..control
                    },
                    value,
                ),
                Field::Integer(value, limits) if !limits.is_empty() => {
                    self.number(*id, control, value, limits.clone())
                }
                Field::Choice(value, labels) => self.dropdown(*id, control, labels, value),
                Field::Scalar(value, range) => {
                    let (lo, hi) = (*range.start(), *range.end());
                    let span = hi - lo;
                    if !span.is_finite() || span <= 0. || !value.is_finite() {
                        false
                    } else {
                        let mut t = (**value - lo) / span;
                        let modified = self.slider(
                            *id,
                            Rect {
                                w: (control.w - 58.).max(14.),
                                ..control
                            },
                            &mut t,
                        );
                        if modified {
                            **value = (lo + t * span).clamp(lo, hi)
                        }
                        self.text(
                            Rect {
                                x: control.x + control.w - 50.,
                                w: 50.,
                                ..control
                            },
                            &format!("{:.2}", **value),
                            self.theme.ink,
                            12.,
                            Align::Right,
                        );
                        modified
                    }
                }
                Field::Integer(..) => false,
            };
            if edit {
                changed(*id)
            }
        }
        height
    }
}
#[test]
#[ignore = "requires a GPU"]
fn folded_sections_omit_controls_and_report_changes() {
    use crate::{shader::viewport, window::Gpu};
    let (g, _) = Gpu::new(&wgpu::Instance::default(), None);
    let mut canvas = Canvas::new(&g);
    let target = viewport(&g, &mut canvas, "fields", 320, 200).unwrap();
    let mut w = Widgets::default();
    let mut open = false;
    let mut on = false;
    let mut changed = vec![];
    for step in 0..3 {
        if step != 0 {
            let y = if step == 1 { 15. } else { 50. };
            w.pointer(150., y, Pointer::Down);
            w.pointer(150., y, Pointer::Up);
        }
        canvas.frame(&g, &target, 1., |c, r| {
            w.draw(c, r, |p| {
                let h = p.inspector(
                    r,
                    0.,
                    &mut [
                        Property {
                            id: 5,
                            label: "Settings",
                            field: Field::Section(&mut open),
                        },
                        Property {
                            id: 6,
                            label: "On",
                            field: Field::Toggle(&mut on),
                        },
                    ],
                    |id| changed.push(id),
                );
                assert_eq!(h, if step == 0 { 36. } else { 72. });
            })
        });
    }
    assert!(on);
    assert_eq!(changed, [5, 6]);
}
