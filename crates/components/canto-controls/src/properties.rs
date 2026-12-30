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
    use canto_gpu::Gpu;
    use canto_paint::viewport;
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

/// A validated inspector edit that can be applied to every selected object.
#[derive(Debug, Clone, Copy, PartialEq)]
pub enum PropertyValue {
    Toggle(bool),
    Integer(i32),
    Scalar(f32),
    Choice(usize),
}
impl Property<'_> {
    /// Apply this field after an inspector change. Objects are indexed into
    /// the current snapshot. The updater may reject an object-specific value.
    /// A successful group change adds one undo step, regardless of its size.
    pub fn apply_to<T: Clone + PartialEq>(
        &self,
        history: &mut canto_history::History<Vec<T>>,
        selection: &[usize],
        mut update: impl FnMut(&mut T, PropertyValue) -> Result<(), String>,
    ) -> Result<bool, String> {
        let value = match &self.field {
            Field::Toggle(x) => PropertyValue::Toggle(**x),
            Field::Integer(x, r) if r.contains(*x) => PropertyValue::Integer(**x),
            Field::Scalar(x, r) if x.is_finite() && r.contains(*x) => PropertyValue::Scalar(**x),
            Field::Choice(x, options) if **x < options.len() => PropertyValue::Choice(**x),
            Field::Section(_) | Field::ReadOnly(_) => return Err("field is not editable".into()),
            _ => return Err(format!("{} is outside its allowed range", self.label)),
        };
        if selection.is_empty() {
            return Ok(false);
        }
        let mut ids = std::collections::BTreeSet::new();
        for &index in selection {
            if index >= history.current().len() || !ids.insert(index) {
                return Err("invalid or duplicate selection".into());
            }
        }
        let mut next = history.current().clone();
        for index in ids {
            update(&mut next[index], value)?;
        }
        Ok(history.push(next))
    }
}

#[test]
fn grouped_property_validation_and_history() {
    use canto_history::History;
    let mut history = History::new(vec![1, 2, 3], 4);
    let mut value = 6;
    let field = Property {
        id: 4,
        label: "gain",
        field: Field::Integer(&mut value, 0..=10),
    };
    let set = |x: &mut i32, v| {
        let PropertyValue::Integer(n) = v else {
            unreachable!()
        };
        *x = n;
        Ok(())
    };
    assert!(
        field
            .apply_to(&mut history, &[0, 1], |x, v| if *x == 2 {
                Err("locked".into())
            } else {
                set(x, v)
            })
            .is_err()
    );
    assert_eq!(history.current(), &[1, 2, 3]);
    assert!(!history.undo());
    assert!(field.apply_to(&mut history, &[0, 0], set).is_err());
    assert!(field.apply_to(&mut history, &[0, 2], set).unwrap());
    assert_eq!(history.current(), &[6, 2, 6]);
    assert!(history.undo());
    assert_eq!(history.current(), &[1, 2, 3]);
    assert!(history.redo());
    assert!(!field.apply_to(&mut history, &[0, 2], set).unwrap());
}

impl PropertyValue {
    /// Uniform value or None for a mixed selection. Stale and empty selections
    /// are errors so the host cannot mistake missing data for an editable mix.
    pub fn consensus<T>(
        objects: &[T],
        selection: &[usize],
        read: impl Fn(&T) -> Self,
    ) -> Result<Option<Self>, String> {
        let (first, rest) = selection.split_first().ok_or("empty selection")?;
        let get = |i: usize| objects.get(i).map(&read).ok_or("stale selection");
        let value = get(*first)?;
        let mut same = true;
        for &i in rest {
            same &= get(i)? == value;
        }
        Ok(same.then_some(value))
    }
}
#[test]
fn mixed_inspector_rejects_stale_entries() {
    let check = |indices: &[usize]| {
        PropertyValue::consensus(&[1, 2, 1], indices, |i| PropertyValue::Integer(*i))
    };
    assert_eq!(check(&[0, 2]).unwrap(), Some(PropertyValue::Integer(1)));
    assert_eq!(check(&[0, 1]).unwrap(), None);
    assert!(check(&[0, 1, 3]).is_err());
}

impl Property<'_> {
    /// Restore a typed inspector value or apply a validated preset. Read-only,
    /// mismatched and out-of-range fields are left untouched.
    pub fn set_value(&mut self, next: PropertyValue) -> Result<bool, String> {
        fn set<T: PartialEq>(v: &mut T, next: T) -> bool {
            if *v == next {
                return false;
            }
            *v = next;
            true
        }
        match (&mut self.field, next) {
            (Field::Toggle(v), PropertyValue::Toggle(b)) => Ok(set(*v, b)),
            (Field::Integer(v, r), PropertyValue::Integer(n)) if r.contains(&n) => Ok(set(*v, n)),
            (Field::Scalar(v, r), PropertyValue::Scalar(x)) if x.is_finite() && r.contains(&x) => {
                Ok(set(*v, x))
            }
            (Field::Choice(v, opts), PropertyValue::Choice(i)) if i < opts.len() => Ok(set(*v, i)),
            _ => Err(format!("invalid preset for {}", self.label)),
        }
    }
}
#[test]
fn reject_invalid_inspector_presets() {
    let mut x = 1.;
    let mut field = Property {
        id: 42,
        label: "Opacity",
        field: Field::Scalar(&mut x, 0.0..=1.),
    };
    assert_eq!(field.set_value(PropertyValue::Scalar(0.25)), Ok(true));
    assert!(field.set_value(PropertyValue::Scalar(f32::NAN)).is_err());
    assert!(field.set_value(PropertyValue::Integer(1)).is_err());
    assert_eq!(x, 0.25);
}
