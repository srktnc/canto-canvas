//! Retain visible rows only. Carets and preedit are composited afterwards.
use super::*;

#[derive(Default)]
struct Row {
    text: String,
    source: usize,
    spans: Vec<Span>,
    folded: bool,
    active: bool,
    selections: Vec<Range<usize>>,
    dirty: bool,
}

#[derive(Default)]
pub(super) struct Rows {
    surface: Option<Surface>,
    rows: Vec<Row>,
    scroll: (f32, f32),
    numbered: bool,
    ring: bool,
}

impl Rows {
    pub fn draw(
        &mut self,
        editor: &Editor,
        canvas: &mut Canvas,
        visible: Range<usize>,
        mut style: impl FnMut(usize, &str) -> Vec<Span>,
        mut draw: impl FnMut(&mut Canvas, &mut dyn FnMut(usize) -> Option<(Vec<Span>, f32)>),
    ) -> usize {
        let r = editor.content();
        let x = editor.bounds.x + PADDING;
        let area = Rect::new(x, r.y, r.x + r.w - x, r.h);
        let scale = canvas.surface_scale().filter(|&s| {
            visible.len() >= 4
                && editor.font.is_none()
                && editor.font_variations.is_empty()
                && editor.fallback_fonts.is_empty()
                && [area.x, area.y, area.w, area.h, LEADING, editor.scroll.1]
                    .iter()
                    .all(|v| (v * s).fract() == 0.)
        });
        let Some(scale) = scale else {
            *self = Self::default();
            draw(canvas, &mut |i| {
                Some((style(i, editor.document.line(i)), 0.))
            });
            return visible.len();
        };
        let bounds = editor.bounds;
        let size = [(bounds.w * scale) as u32, (bounds.h * scale) as u32];
        let resize = !self
            .surface
            .as_ref()
            .is_some_and(|s| s.matches(canvas, size, scale));
        if resize {
            self.surface = Surface::new(canvas, size, scale);
        }
        let Some(surface) = &mut self.surface else {
            draw(canvas, &mut |i| {
                Some((style(i, editor.document.line(i)), 0.))
            });
            return visible.len();
        };
        // Keep aligned rows at stable physical slots and wrap the image at
        // presentation. Partial rows use the conventional clipped viewport.
        let count = (area.h / LEADING) as usize;
        // Stay on the normal path until scrolling starts. The clipped guard
        // row at rest also primes the font atlas before a scale change.
        let ring = (editor.scroll.1 > 0. || self.ring)
            && (area.h % LEADING) == 0.
            && editor.scroll.1 % LEADING == 0.
            && visible.len() >= count;
        let visible = if ring {
            visible.start..visible.start + count
        } else {
            visible
        };
        let old_start = (self.scroll.1 / LEADING) as usize;
        let all = resize
            || self.ring != ring
            || self.scroll.0 != editor.scroll.0
            || (!ring && self.scroll.1 != editor.scroll.1)
            || self.numbered != editor.line_numbers
            || self.rows.len() != visible.len();
        self.ring = ring;
        if ring && !all {
            self.rows
                .rotate_left((visible.start % count + count - old_start % count) % count);
        }
        let slot_y = |visual: usize| {
            if ring {
                LEADING * (visual % count) as f32
            } else {
                LEADING * visual as f32 - editor.scroll.1
            }
        };
        self.scroll = editor.scroll;
        self.numbered = editor.line_numbers;
        self.rows.resize_with(visible.len(), Row::default);
        let mut dirty = 0;
        let caret = editor.document.row();
        for (slot, visual) in self.rows.iter_mut().zip(visible.clone()) {
            let i = editor.source_row(visual);
            let text = editor.document.line(i);
            let spans = style(i, text);
            let range = editor.document.line_range(i);
            let active = editor.focus && editor.line_numbers && i == caret;
            let folded = editor.is_folded(i);
            let selections: Vec<_> = editor
                .document
                .selections()
                .enumerate()
                .filter_map(|(n, s)| {
                    if s.is_empty() {
                        if !editor.focus || n == 0 || s.start < range.start || s.start > range.end {
                            return None;
                        }
                    } else if s.end <= range.start || s.start >= range.end {
                        return None;
                    }
                    Some(s.start.saturating_sub(range.start)..(s.end - range.start).min(text.len()))
                })
                .collect();
            slot.dirty = all
                || (editor.line_numbers && slot.source != i)
                || slot.text != text
                || slot.spans != spans
                || slot.folded != folded
                || slot.active != active
                || slot.selections != selections;
            if slot.dirty {
                dirty += 1;
                text.clone_into(&mut slot.text);
                slot.spans = spans;
                slot.folded = folded;
                slot.active = active;
                slot.source = i;
                slot.selections = selections;
            }
        }
        if dirty > 0 {
            surface.update(canvas, |c| {
                let bg = Color::hex("111119");
                if all {
                    c.vg.clear_rect(0, 0, size[0], size[1], bg);
                } else {
                    for (slot, visual) in self.rows.iter().zip(visible.clone()) {
                        if slot.dirty {
                            let y = PADDING + slot_y(visual);
                            let top = (y * scale).max(0.) as u32;
                            let bottom = (((y + LEADING) * scale) as u32).min(size[1]);
                            if bottom > top {
                                c.vg.clear_rect(0, top, size[0], bottom - top, bg);
                            }
                        }
                    }
                }
                c.vg.translate(-bounds.x, -bounds.y);
                let mut rows = self.rows.iter().zip(visible.clone());
                draw(c, &mut |_| {
                    let (row, visual) = rows.next()?;
                    row.dirty.then(|| {
                        (
                            row.spans.clone(),
                            slot_y(visual) - (LEADING * visual as f32 - editor.scroll.1),
                        )
                    })
                });
            });
        }
        let offset = if ring { slot_y(visible.start) } else { 0. };
        if offset == 0. {
            surface.present(canvas, bounds, area);
        } else {
            let split = area.h - offset;
            surface.present(
                canvas,
                Rect {
                    y: bounds.y - offset,
                    ..bounds
                },
                Rect { h: split, ..area },
            );
            surface.present(
                canvas,
                Rect {
                    y: bounds.y + split,
                    ..bounds
                },
                Rect {
                    y: area.y + split,
                    h: offset,
                    ..area
                },
            );
        }
        dirty
    }
}

#[test]
#[ignore = "requires a GPU"]
fn retained_rows_match_uncached_editing() {
    compare_retained(&"let title = \"İstanbul\"; // editor\n".repeat(60));
    let varied: String = (0..60)
        .map(|i| format!("let title = \"İstanbul\"; // editor {i}\n"))
        .collect();
    compare_retained(&varied);
}

#[cfg(test)]
fn compare_retained(source: &str) {
    use crate::window::Gpu;
    let (gpu, _) = Gpu::new(&wgpu::Instance::default(), None);
    let mut c = Canvas::new(&gpu);
    let target = crate::shader::viewport(&gpu, &mut c, "rows", 720, 480).unwrap();
    let mut cached = Editor::new(source, true);
    let mut direct = Editor::new(source, true);
    direct.font = Some(c.sans);
    for frame in 0..17 {
        let mut capture = |editor: &mut Editor| {
            editor.highlight = Some(rust_syntax);
            editor.line_numbers = true;
            editor.focus = true;
            match frame {
                2 => editor.document.insert("ü"),
                3 => editor.document.delete(false),
                4 => editor.document.move_to(15, true),
                5 => editor.document.move_to(21, false),
                6 => editor.scroll.1 = 36.,
                7 => {
                    editor.toggle_fold(2..5);
                }
                8 => editor.document.insert("\n"),
                11 => {
                    let varied: String = (0..60).map(|i| format!("let value = {i};\n")).collect();
                    editor.document = Document::new(&varied, true);
                    editor.scroll_to_y(48.);
                }
                12 => editor.scroll_to_y(72.),
                13 => editor.scroll_to_y(48.),
                14 => editor.scroll_to_y(432.),
                15 => editor.scroll_to_y(455.),
                16 => editor.scroll_to_y(0.),
                _ => {}
            }
            c.frame(
                &gpu,
                &target,
                if (9..=10).contains(&frame) { 2. } else { 1. },
                |c, r| editor.draw(c, r),
            );
            canto_gpu::read_rgba(&gpu, &target).unwrap()
        };
        let actual = capture(&mut cached);
        let expected = capture(&mut direct);
        if frame == 1 || frame == 10 {
            assert_eq!(cached.painted_rows(), 0);
        }
        if matches!(frame, 2 | 3 | 12 | 13) {
            assert_eq!(cached.painted_rows(), 1);
        }
        let diff = actual
            .iter()
            .zip(&expected)
            .filter(|(a, b)| a.abs_diff(**b) > 1)
            .count();
        assert_eq!(diff, 0, "frame {frame}");
    }
}

#[test]
#[ignore = "requires a GPU"]
fn multiple_editors_keep_independent_surfaces() {
    use crate::window::Gpu;
    let (gpu, _) = Gpu::new(&wgpu::Instance::default(), None);
    let mut canvas = Canvas::new(&gpu);
    let target = crate::shader::viewport(&gpu, &mut canvas, "two", 720, 480).unwrap();
    let mut left = Editor::new(&"first\n".repeat(60), true);
    let mut right = Editor::new(&"second\n".repeat(60), true);
    let mut last = Vec::new();
    for frame in 0..3 {
        if frame == 2 {
            left.document.insert("changed");
        }
        canvas.frame(&gpu, &target, 1., |c, _| {
            left.draw(c, Rect::new(0., 0., 360., 480.));
            right.draw(c, Rect::new(360., 0., 360., 480.));
        });
        let pixels = canto_gpu::read_rgba(&gpu, &target).unwrap();
        if frame > 0 {
            assert_eq!(right.painted_rows(), 0);
            assert_eq!(left.painted_rows(), usize::from(frame == 2));
            assert!(
                pixels
                    .as_chunks::<2880>()
                    .0
                    .iter()
                    .zip(last.as_chunks::<2880>().0.iter())
                    .all(|(a, b)| a[360 * 4..] == b[360 * 4..])
            );
            assert_eq!(pixels == last, frame == 1);
        }
        last = pixels;
    }
}

#[test]
#[ignore = "requires a GPU"]
fn scaled_scroll_across_partial_and_aligned_rows() {
    use crate::window::Gpu;
    let (gpu, _) = Gpu::new(&wgpu::Instance::default(), None);
    let mut c = Canvas::new(&gpu);
    let t = crate::shader::viewport(&gpu, &mut c, "scaled", 720, 480).unwrap();
    let text: String = (0..60)
        .map(|i| format!("let title = \"İstanbul\"; // editor {i}\n"))
        .collect();
    let mut cached = Editor::new(&text, true);
    let mut direct = Editor::new(&text, true);
    direct.font = Some(c.sans);
    for (scale, top) in [
        (1., 0.),
        (1., 36.),
        (2., 36.),
        (2., 48.),
        (2., 72.),
        (2., 192.),
        (2., 216.),
        (2., 192.),
    ] {
        let mut render = |editor: &mut Editor| {
            editor.highlight = Some(rust_syntax);
            editor.line_numbers = true;
            editor.focus = true;
            editor.scroll_to_y(top);
            c.frame(&gpu, &t, scale, |c, r| editor.draw(c, r));
            canto_gpu::read_rgba(&gpu, &t).unwrap()
        };
        let a = render(&mut cached);
        let b = render(&mut direct);
        assert!(
            a.iter().zip(&b).all(|(x, y)| x.abs_diff(*y) <= 1),
            "scale={scale}, top={top}"
        );
        if scale == 2. && (top == 72. || top == 216.) {
            assert_eq!(cached.painted_rows(), 1);
        }
    }
}
