use super::*;
use canto_editor_view::Editor;
pub use canto_widgets::{DataGrid, Date, Dock, Entry, FileExplorer};
use std::path::PathBuf;
impl Panel<'_> {
    pub fn date_picker(&mut self, ids: [u64; 3], r: Rect, date: &mut Date) -> bool {
        let old = *date;
        let width = (r.w - 12.) / 3.;
        let part = |n: f32| Rect {
            x: r.x + n * (width + 6.),
            w: width,
            ..r
        };
        self.number(ids[0], part(0.), &mut date.year, 1..=9999);
        self.number(ids[1], part(1.), &mut date.month, 1..=12);
        let days = date.days_in_month();
        self.number(ids[2], part(2.), &mut date.day, 1..=days);
        old != *date
    }
    pub fn swatches(&mut self, id: u64, r: Rect, palette: &[Color], choice: &mut usize) -> bool {
        if palette.is_empty() {
            return false;
        }
        let old = *choice;
        if let Some((key, i)) = self.state.click
            && key == id
        {
            *choice = i
        }
        *choice = choice
            .saturating_add_signed(self.step(id) as isize)
            .min(palette.len() - 1);
        let w = (r.w + 8.) / palette.len() as f32;
        for (i, color) in palette.iter().enumerate() {
            let b = Rect {
                x: r.x + i as f32 * w,
                w: w - 8.,
                ..r
            };
            self.hit((id, i), b);
            if i == *choice || self.hot((id, i), b) {
                self.fill(
                    b,
                    9.,
                    if i == *choice {
                        self.theme.ink
                    } else {
                        self.theme.muted
                    },
                );
                self.fill(b.inset(2.), 7., self.theme.panel);
            }
            self.fill(b.inset(4.), 5., *color);
        }
        old != *choice
    }
    /// HSL channels are represented by fractions in the closed interval 0 to 1.
    pub fn color_picker(&mut self, ids: [u64; 3], r: Rect, hsl: &mut [f32; 3]) -> Color {
        let h = r.h / 3.;
        for (i, channel) in hsl.iter_mut().enumerate() {
            let y = r.y + i as f32 * h;
            self.label(Rect::new(r.x, y, 22., h), ["H", "S", "L"][i]);
            self.slider(ids[i], Rect::new(r.x + 26., y, r.w - r.h - 38., h), channel);
        }
        let color = Color::hsl(hsl[0], hsl[1], hsl[2]);
        self.fill(
            Rect {
                x: r.x + r.w - r.h,
                w: r.h,
                ..r
            },
            9.,
            color,
        );
        color
    }
    /// Drag the divider to change the dock fraction. Returns the panel and main bounds.
    pub fn split(&mut self, id: u64, r: Rect, edge: Dock, fraction: &mut f32) -> (Rect, Rect) {
        self.split_target((id, 0), r, edge, fraction)
    }
    pub(super) fn split_target(
        &mut self,
        key: Target,
        r: Rect,
        edge: Dock,
        fraction: &mut f32,
    ) -> (Rect, Rect) {
        let (origin, span, cursor) = if edge.vertical() {
            (r.y, r.h, self.state.pointer.1)
        } else {
            (r.x, r.w, self.state.pointer.0)
        };
        if self.state.drag == Some(key) {
            let t = (cursor - origin - 5.) / (span - 10.).max(1.);
            *fraction = if edge.reversed() { 1. - t } else { t };
        }
        *fraction = (*fraction
            + (if self.state.focus == Some(key) {
                self.state.step
            } else {
                0
            }) as f32
                * 0.02)
            .clamp(0.1, 0.9);
        let (panel, main, handle) = edge.parts(r, *fraction);
        self.hit(key, handle);
        let line = if edge.vertical() {
            Rect {
                y: handle.y + 4.,
                h: 2.,
                ..handle
            }
        } else {
            Rect {
                x: handle.x + 4.,
                w: 2.,
                ..handle
            }
        };
        self.fill(
            line,
            1.,
            if self.hot(key, handle) {
                self.theme.accent
            } else {
                self.theme.surface
            },
        );
        (panel, main)
    }
    pub fn text_input(&mut self, r: Rect, editor: &mut Editor) {
        editor.draw(self.canvas, r)
    }
    /// Pass a depth for indentation and `Some(&mut open)` for branches.
    pub fn tree_row(
        &mut self,
        id: u64,
        r: Rect,
        depth: usize,
        label: &str,
        branch: Option<&mut bool>,
        selected: bool,
    ) -> bool {
        let clicked = self.hit((id, 0), r);
        if selected || self.hot((id, 0), r) {
            self.fill(
                r,
                6.,
                if selected {
                    self.theme.hover
                } else {
                    self.theme.surface
                },
            )
        }
        let x = r.x + 8. + 16. * depth as f32;
        if let Some(open) = branch {
            if clicked {
                *open = !*open
            }
            self.text(
                Rect { x, w: 16., ..r },
                if *open { "−" } else { "+" },
                self.theme.accent,
                17.,
                Align::Left,
            );
        }
        self.label(
            Rect {
                x: x + 20.,
                w: (r.x + r.w - x - 24.).max(0.),
                ..r
            },
            label,
        );
        clicked
    }
    /// Column controls emit sorting requests. The cell callback only runs for visible rows.
    pub fn grid(
        &mut self,
        id: u64,
        r: Rect,
        headers: &[&str],
        model: &mut DataGrid,
        cell: impl FnMut(usize, usize) -> String,
    ) {
        self.grid_columns(id, r, headers, model, (0, 0, headers.len()), cell)
    }
    pub(super) fn grid_columns(
        &mut self,
        id: u64,
        r: Rect,
        headers: &[impl AsRef<str>],
        model: &mut DataGrid,
        (pinned, first, end): (usize, usize, usize),
        mut cell: impl FnMut(usize, usize) -> String,
    ) {
        if headers.is_empty() || r.h <= 38. {
            return;
        }
        let cols = (0..pinned).chain(first..end);
        let w = r.w / (pinned + end - first) as f32;
        for (slot, i) in cols.clone().enumerate() {
            let label = headers[i].as_ref();
            let key = (id, i + 1);
            let b = Rect {
                x: r.x + w * slot as f32,
                w: w - 2.,
                h: 34.,
                ..r
            };
            let title = match model.sort {
                Some((n, asc)) if n == i => format!("{label} {}", if asc { "↑" } else { "↓" }),
                _ => label.to_string(),
            };
            if self.button_part(key, b, &title, false) {
                model.sort_by(i)
            }
        }
        let body = Rect {
            y: r.y + 38.,
            h: r.h - 38.,
            ..r
        };
        model.rows.set_viewport(body.h);
        self.canvas.vg.save();
        self.canvas
            .vg
            .intersect_scissor(body.x, body.y, body.w, body.h);
        for row in model.rows.visible(0) {
            let y = body.y + model.rows.position(row);
            let key = (id, headers.len() + row + 1);
            let line = Rect {
                x: body.x,
                y,
                w: r.w,
                h: model.rows.size(row),
            };
            let top = line.y.max(body.y);
            let hit = Rect {
                y: top,
                h: (line.y + line.h).min(body.y + body.h) - top,
                ..line
            };
            if self.hit(key, hit) {
                model.selected = Some(row);
            }
            if model.selected == Some(row) || self.hot(key, hit) {
                self.fill(line, 6., self.theme.hover)
            }
            for (slot, col) in cols.clone().enumerate() {
                self.text(
                    Rect {
                        x: r.x + w * slot as f32 + 9.,
                        w: (w - 16.).max(0.),
                        ..line
                    },
                    &cell(row, col),
                    self.theme.ink,
                    13.,
                    Align::Left,
                )
            }
        }
        self.canvas.vg.restore();
        let (y, h) = model.rows.thumb(body.h, 26.);
        if h < body.h {
            self.fill(
                Rect::new(body.x + body.w - 4., body.y + y, 4., h),
                2.,
                self.theme.muted,
            )
        }
    }
    /// Return the selected entry path. The host decides whether to enter it.
    pub fn explorer(&mut self, id: u64, r: Rect, files: &mut FileExplorer) -> Option<PathBuf> {
        let previous = files.grid.sort;
        let entries = &mut files.entries;
        self.grid(
            id,
            r,
            &["Name", "Kind", "Size"],
            &mut files.grid,
            |i, col| {
                let item = &entries[i];
                match col {
                    0 => item
                        .path
                        .file_name()
                        .unwrap_or_default()
                        .to_string_lossy()
                        .into_owned(),
                    1 if item.directory => "Folder".into(),
                    1 => item
                        .path
                        .extension()
                        .unwrap_or_default()
                        .to_string_lossy()
                        .into_owned(),
                    _ if item.directory => "—".into(),
                    _ => format!("{} B", item.bytes),
                }
            },
        );
        if previous != files.grid.sort
            && let Some((col, asc)) = files.grid.sort
        {
            entries.sort_by(|a, b| {
                let ord = match col {
                    0 => a.path.cmp(&b.path),
                    1 => a
                        .directory
                        .cmp(&b.directory)
                        .then(a.path.extension().cmp(&b.path.extension())),
                    _ => a.bytes.cmp(&b.bytes),
                };
                if asc { ord } else { ord.reverse() }
            });
        }
        files
            .grid
            .selected
            .and_then(|i| entries.get(i))
            .map(|e| e.path.clone())
    }
    /// Call in the overlay pass. The returned value is the original command index.
    pub fn command_palette(
        &mut self,
        id: u64,
        r: Rect,
        query: &mut Editor,
        commands: &[&str],
    ) -> Option<usize> {
        self.modal(r);
        self.text_input(Rect::new(r.x + 14., r.y + 14., r.w - 28., 40.), query);
        let filter = query.document.text().to_lowercase();
        let mut y = r.y + 64.;
        for (i, name) in commands.iter().enumerate() {
            if !name.to_lowercase().contains(&filter) {
                continue;
            }
            if y + 42. > r.y + r.h {
                break;
            }
            if self.button_part(
                (id, i),
                Rect::new(r.x + 14., y, r.w - 28., 34.),
                name,
                false,
            ) {
                return Some(i);
            }
            y += 40.;
        }
        None
    }
    pub fn context_menu(&mut self, id: u64, anchor: (f32, f32), items: &[&str]) -> Option<usize> {
        let w = 200f32.min(self.area.w);
        let h = items.len() as f32 * 36. + 8.;
        let x = anchor.0.min(self.area.x + self.area.w - w).max(self.area.x);
        let y = anchor.1.min(self.area.y + self.area.h - h).max(self.area.y);
        self.state.hits.clear();
        self.fill(Rect::new(x, y, w, h), 9., self.theme.panel);
        for (i, text) in items.iter().enumerate() {
            if self.button_part(
                (id, i),
                Rect::new(x + 4., y + 4. + i as f32 * 36., w - 8., 34.),
                text,
                false,
            ) {
                return Some(i);
            }
        }
        None
    }
}
