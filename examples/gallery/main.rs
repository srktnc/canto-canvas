//! Example of an immediate widget layer in one retained Canvas slot.
use canto_canvas::{
    editor::{Editor, rust_syntax},
    paint::*,
    snapshot,
    ui::Ui,
    widgets::{Commands, Date, Dock, FileExplorer, Panel, Widgets},
    window::{self, Gpu, Scene},
};
use std::{
    path::{Path as FilePath, PathBuf},
    time::{Duration, Instant},
};
use winit::{
    event::{MouseButton, MouseScrollDelta, WindowEvent},
    keyboard::{Key, NamedKey},
    window::Window,
};

const ROOT: &str = env!("CARGO_MANIFEST_DIR");
const PAGES: [&str; 3] = ["Controls", "Editor", "Workspace"];
const COMMANDS: [&str; 5] = [
    "Show controls",
    "Open code editor",
    "Browse workspace",
    "Toggle movement",
    "Select all code",
];
const CODE: &str = r#"// Render only the visible rows.
use canto_canvas::virtual_list::VirtualList;

fn main() {
    let mut rows = VirtualList::new(100_000, 36.0);
    rows.set_viewport(680.0);
    rows.jump_to(18_000.0);

    for index in rows.visible(2) {
        let y = rows.position(index);
        println!("Row {index} at {y}px");
    }
}
"#;
struct Model {
    page: usize,
    name: Editor,
    code: Editor,
    query: Editor,
    commands: Commands,
    show_palette: bool,
    context: Option<(f32, f32)>,
    preset: usize,
    palette: usize,
    detail: i32,
    amount: f32,
    style: usize,
    mirror: bool,
    enabled: bool,
    advanced: bool,
    date: Date,
    hsl: [f32; 3],
    fraction: f32,
    dock: usize,
    branch: bool,
    files: Option<FileExplorer>,
    file_area: Rect,
    note: Option<(String, Instant)>,
    dirty: bool,
    angle: f32,
}
fn input(text: &str, hint: &str) -> Editor {
    let mut e = Editor::new(text, false);
    e.placeholder = hint.into();
    e
}
fn editor(text: &str) -> Editor {
    let mut e = Editor::new(text, true);
    e.line_numbers = true;
    e.highlight = Some(rust_syntax);
    e
}
impl Default for Model {
    fn default() -> Self {
        Self {
            page: 0,
            name: input("Orbital bloom", "Untitled study"),
            code: editor(CODE),
            commands: Commands::new(&COMMANDS),
            query: input("", "Filter commands"),
            show_palette: false,
            context: None,
            preset: 0,
            palette: 0,
            detail: 36,
            amount: 0.68,
            style: 0,
            mirror: true,
            enabled: true,
            advanced: false,
            date: Date {
                year: 2026,
                month: 12,
                day: 25,
            },
            hsl: [0.71, 0.78, 0.76],
            fraction: 0.27,
            dock: 0,
            branch: true,
            files: None,
            file_area: Rect::default(),
            note: None,
            dirty: false,
            angle: 0.,
        }
    }
}

fn heading(p: &mut Panel<'_>, r: Rect, s: &str) {
    p.canvas.vg.save();
    p.canvas.vg.intersect_scissor(r.x, r.y, r.w.max(0.), r.h);
    p.canvas.text(
        r,
        s,
        p.canvas.font(p.theme.ink, 31., 400., true),
        Align::Left,
    );
    p.canvas.vg.restore()
}
fn row(p: &mut Panel<'_>, r: Rect, s: &str) {
    p.text(r, s, p.theme.muted, 13., Align::Left)
}
fn sketch(p: &mut Panel<'_>, r: Rect, m: &Model, color: Color) {
    let (x, y) = r.center();
    let radius = r.h.min(r.w) * 0.38;
    p.canvas.rect(
        r,
        13.,
        &Paint::radial_gradient(
            x,
            y,
            0.,
            radius * 1.9,
            Color {
                r: color.r * 0.21,
                g: color.g * 0.16,
                b: color.b * 0.3,
                a: 1.,
            },
            Color::hex("10101b"),
        ),
    );
    let line_count = m.detail;
    for j in 0..line_count {
        let v = j as f32 / (line_count - 1) as f32;
        let mut path = Path::new();
        for k in 0..=150 {
            let t = k as f32 / 150. * std::f32::consts::TAU;
            let a = m.angle + v * std::f32::consts::PI;
            let wave = ((m.preset + 2) as f32 * t + v * 4. + m.angle).sin();
            let u = radius * t.cos() * (1. + 0.16 * wave);
            let b = radius * t.sin() * (0.18 + 0.6 * m.amount + 0.17 * wave);
            let xx = x + u * a.cos() - b * a.sin();
            let yy = y + u * a.sin() + b * a.cos();
            if k == 0 {
                path.move_to(xx, yy)
            } else {
                path.line_to(xx, yy)
            }
        }
        path.close();
        let mut ink = Paint::linear_gradient(
            x - radius,
            y + radius,
            x + radius,
            y - radius,
            Color { a: 0.86, ..color },
            Color {
                a: 0.9,
                ..if m.mirror {
                    Color::hex("ffb883")
                } else {
                    color
                }
            },
        );
        ink.set_line_width(if m.style == 0 { 1.25 } else { 2.6 });
        p.canvas.vg.stroke_path(&path, &ink);
    }
}
impl Model {
    fn notify(&mut self, s: impl Into<String>) {
        self.note = Some((s.into(), Instant::now()));
    }
    fn folder(&mut self, path: PathBuf) {
        if !path.starts_with(ROOT) {
            return;
        }
        match FileExplorer::open(path) {
            Ok(files) => self.files = Some(files),
            Err(e) => self.notify(e.to_string()),
        }
    }
    fn controls(&mut self, p: &mut Panel<'_>, r: Rect) {
        let gap = 20.;
        let w = (r.w * 0.43).clamp(392., 500.);
        let form = Rect { w, ..r };
        let preview = Rect {
            x: r.x + w + gap,
            w: r.w - w - gap,
            ..r
        };
        p.card(form);
        p.card(preview);
        let pad = 24.;
        let width = w - pad * 2.;
        let rect = |top, h| Rect::new(form.x + pad, form.y + top, width, h);
        let slot = |top| Rect::new(form.x + w - pad - 160., form.y + top, 160., 34.);
        heading(p, rect(18., 42.), "Parameters");
        row(p, rect(68., 22.), "Study name");
        p.text_input(rect(96., 42.), &mut self.name);
        row(p, rect(151., 34.), "Geometry");
        p.dropdown(
            10,
            slot(151.),
            &["Orbit", "Petals", "Rings", "Weave"],
            &mut self.preset,
        );
        row(p, rect(201., 34.), "Line count");
        p.number(11, slot(201.), &mut self.detail, 4..=72);
        row(p, rect(248., 28.), "Amplitude");
        p.text(
            rect(248., 28.),
            &format!("{:.0}%", self.amount * 100.),
            p.theme.ink,
            14.,
            Align::Right,
        );
        p.slider(12, rect(278., 24.), &mut self.amount);
        p.divider(rect(319., 1.));
        let mut line = rect(331., 32.);
        line.w = width / 2.;
        p.radio(13, line, "Fine lines", 0, &mut self.style);
        line.x += line.w;
        p.radio(14, line, "Bold lines", 1, &mut self.style);
        p.checkbox(15, rect(370., 34.), "Warm gradient", &mut self.mirror);
        let y = form.h - 64.;
        if p.primary(
            16,
            Rect {
                w: width - 122.,
                ..rect(y, 40.)
            },
            if self.enabled {
                "Pause movement"
            } else {
                "Play movement"
            },
        ) {
            self.enabled = !self.enabled;
        }
        if p.button(
            17,
            Rect {
                x: form.x + w - pad - 110.,
                w: 110.,
                ..rect(y, 40.)
            },
            "Reset",
        ) {
            *self = Self::default();
            self.notify("Study reset");
        }
        let inner = preview.inset(pad);
        let swatch = ["b59aff", "74d7ee", "82e8b3", "f0cf75", "f599ae"].map(Color::hex);
        let color = if self.advanced {
            Color::hsl(self.hsl[0], self.hsl[1], self.hsl[2])
        } else {
            swatch[self.palette]
        };
        p.theme.accent = color;
        heading(
            p,
            Rect {
                h: 42.,
                w: inner.w - 100.,
                ..inner
            },
            if self.name.document.text().is_empty() {
                "Untitled"
            } else {
                self.name.document.text()
            },
        );
        p.badge(
            Rect::new(inner.x + inner.w - 82., inner.y + 6., 82., 28.),
            if self.enabled { "Live" } else { "Paused" },
            if self.enabled {
                Color::hex("85ebc1")
            } else {
                p.theme.muted
            },
        );
        if self.enabled {
            p.spinner(
                Rect::new(inner.x + inner.w - 77., inner.y + 13., 14., 14.),
                self.angle * 3.,
            )
        }
        let menu_y = inner.y + inner.h - 36.;
        let y = menu_y - if self.advanced { 143. } else { 64. };
        let field = Rect::new(inner.x, inner.y + 58., inner.w, y - inner.y - 78.);
        sketch(p, field, self, color);
        if self.advanced {
            p.color_picker(
                [30, 31, 32],
                Rect::new(inner.x, y, inner.w, 80.),
                &mut self.hsl,
            );
            p.date_picker(
                [33, 34, 35],
                Rect::new(inner.x, y + 91., inner.w, 30.),
                &mut self.date,
            );
        } else {
            row(p, Rect::new(inner.x, y, 70., 42.), "Palette");
            p.swatches(
                19,
                Rect::new(inner.x + 74., y, inner.w - 74., 42.),
                &swatch,
                &mut self.palette,
            );
        }
        p.divider(Rect::new(inner.x, menu_y - 8., inner.w, 1.));
        let date = format!(
            "Custom HSL & date      {:04}-{:02}-{:02}",
            self.date.year, self.date.month, self.date.day
        );
        if p.accordion(
            18,
            Rect::new(inner.x, menu_y, inner.w, 36.),
            &date,
            &mut self.advanced,
        ) {
            self.dirty = true;
        }
    }
    fn edit(&mut self, p: &mut Panel<'_>, r: Rect) {
        p.card(r);
        let inside = r.inset(22.);
        heading(p, Rect { h: 38., ..inside }, "Code editor");
        let button = |x, w| Rect::new(inside.x + inside.w - x, inside.y, w, 36.);
        if p.icon_button(40, button(389., 70.), "Undo", "Undo edit") {
            self.code.document.undo()
        }
        if p.icon_button(41, button(311., 70.), "Redo", "Redo edit") {
            self.code.document.redo()
        }
        if p.button(42, button(233., 128.), "100k lines") {
            self.code = editor("let color = 0xA8B1FF;\n".repeat(100_000).trim_end());
            self.notify("Loaded 100,000 code lines");
        }
        if p.button(43, button(97., 97.), "Sample") {
            self.code = editor(CODE)
        }
        let field = Rect::new(inside.x, inside.y + 56., inside.w, inside.h - 98.);
        p.text_input(field, &mut self.code);
        let d = &self.code.document;
        let info = format!(
            "Line {} of {}     Column {}     Selection {} bytes",
            d.row() + 1,
            d.line_count(),
            d.column() + 1,
            d.selection().len()
        );
        let status = Rect::new(inside.x, inside.y + inside.h - 26., inside.w, 24.);
        row(p, status, &info);
        let label = self
            .code
            .clipboard_error
            .as_deref()
            .unwrap_or("Line numbers");
        p.text(
            Rect {
                w: status.w - 62.,
                ..status
            },
            label,
            p.theme.muted,
            13.,
            Align::Right,
        );
        p.switch(
            44,
            Rect::new(status.x + status.w - 42., status.y, 42., 24.),
            &mut self.code.line_numbers,
        );
        p.progress(
            Rect::new(field.x, field.y + field.h, field.w, 2.),
            (d.row() + 1) as f32 / d.line_count() as f32,
        );
    }
    fn workspace(&mut self, p: &mut Panel<'_>, r: Rect) {
        if self.files.is_none() {
            self.folder(ROOT.into())
        }
        let (side, main) = p.split(
            50,
            r,
            if self.dock == 0 {
                Dock::Left
            } else {
                Dock::Right
            },
            &mut self.fraction,
        );
        p.card(side);
        p.card(main);
        let inner = side.inset(12.);
        let panel = main.inset(20.);
        if p.button(
            51,
            Rect {
                x: inner.x,
                y: inner.y,
                w: inner.w,
                h: 36.,
            },
            if self.dock == 0 {
                "Dock right"
            } else {
                "Dock left"
            },
        ) {
            self.dock = 1 - self.dock;
            self.dirty = true;
        }
        let root = FilePath::new(ROOT);
        let current = self
            .files
            .as_ref()
            .map(|files| files.directory.clone())
            .unwrap_or_else(|| root.to_owned());
        let line = |i: f32| Rect::new(inner.x, inner.y + 56. + i * 38., inner.w, 36.);
        if p.tree_row(
            52,
            line(0.),
            0,
            "Canto Canvas",
            Some(&mut self.branch),
            current == root,
        ) {
            self.folder(root.into())
        }
        if self.branch {
            for (i, name) in ["src", "demo", "examples", "docs", "tests", "fonts"]
                .iter()
                .enumerate()
            {
                let path = root.join(name);
                if p.tree_row(
                    53 + i as u64,
                    line(i as f32 + 1.),
                    1,
                    name,
                    None,
                    path == current,
                ) {
                    self.folder(path)
                }
            }
        }
        let relative = current.strip_prefix(root).unwrap().to_string_lossy();
        heading(
            p,
            Rect {
                h: 44.,
                w: panel.w - 76.,
                ..panel
            },
            if relative.is_empty() {
                "Project files"
            } else {
                &relative
            },
        );
        if current != root
            && p.button(
                61,
                Rect::new(panel.x + panel.w - 68., panel.y, 68., 36.),
                "Up",
            )
            && let Some(parent) = current.parent()
        {
            self.folder(parent.into());
            self.dirty = true;
        }
        self.file_area = Rect::new(panel.x, panel.y + 58., panel.w, panel.h - 108.);
        if let Some(files) = self.files.as_mut() {
            files.grid.rows.advance(Duration::from_millis(16));
            let path = p.explorer(62, self.file_area, files);
            let status = Rect::new(panel.x, panel.y + panel.h - 34., panel.w - 140., 34.);
            row(
                p,
                status,
                &path.as_ref().and_then(|n| n.file_name()).map_or_else(
                    || format!("{} entries", files.entries.len()),
                    |n| n.to_string_lossy().into_owned(),
                ),
            );
            if let Some(path) = path
                && files
                    .grid
                    .selected
                    .is_some_and(|i| files.entries[i].directory)
                && p.primary(
                    63,
                    Rect::new(panel.x + panel.w - 130., status.y, 130., 34.),
                    "Enter folder",
                )
            {
                self.folder(path);
                self.dirty = true;
            }
        }
    }
    fn command(&mut self, index: usize) {
        match index {
            0..=2 => self.page = index,
            3 => {
                self.page = 0;
                self.enabled = !self.enabled
            }
            _ => {
                self.page = 1;
                self.code.document.select_all();
            }
        }
        self.show_palette = false;
        self.context = None;
        self.dirty = true;
    }
    fn draw(&mut self, p: &mut Panel<'_>) {
        let r = p.area;
        let head = Rect::new(r.x + 18., r.y + 17., r.w - 36., 38.);
        heading(p, Rect { w: 235., ..head }, "Canto Canvas");
        p.tabs(
            1,
            Rect::new(r.center().0 - 168., head.y, 336., 38.),
            &PAGES,
            &mut self.page,
        );
        if p.button(
            2,
            Rect::new(head.x + head.w - 148., head.y, 148., 38.),
            "Commands   /",
        ) {
            self.show_palette = true
        }
        p.divider(Rect::new(head.x, head.y + 54., head.w, 1.));
        let body = Rect::new(head.x, head.y + 76., head.w, r.h - 150.);
        match self.page {
            0 => self.controls(p, body),
            1 => self.edit(p, body),
            _ => self.workspace(p, body),
        }
        let foot = Rect::new(r.x + 18., r.y + r.h - 43., r.w - 36., 32.);
        row(p, foot, "WIDGET GALLERY     /     Canto Canvas");
        p.text(
            foot,
            "Tab to navigate   ·   Right-click for menu",
            p.theme.muted,
            13.,
            Align::Right,
        );
        if let Some((message, at)) = &self.note {
            if at.elapsed() < Duration::from_secs(2) {
                p.toast(
                    Rect::new(foot.center().0 - 140., foot.y, 280., 32.),
                    message,
                )
            } else {
                self.note = None
            }
        }
        if self.show_palette {
            let (x, y) = r.center();
            if let Some(i) = self.commands.palette(
                p,
                90,
                Rect::new(x - 210., y - 140., 420., 280.),
                &mut self.query,
            ) {
                self.command(i)
            }
        } else if let Some(at) = self.context
            && let Some(i) = self.commands.context(p, 91, at)
        {
            self.command(i)
        }
    }
}

struct Gallery {
    canvas: Canvas,
    ui: Ui,
    widgets: Widgets,
    model: Model,
    last: Instant,
    redraw: bool,
    command: bool,
}
impl Gallery {
    fn new(gpu: &Gpu, page: usize) -> Self {
        let ui = Ui::parse(
            "<Window><Canvas/></Window>",
            &canto_canvas::shadcn::DARK
                .application("Window{background:var(--cn-bg); padding:0 14px} Canvas{flex-grow:1}"),
        )
        .unwrap();
        Self {
            canvas: Canvas::new(gpu),
            ui,
            widgets: canto_canvas::design::themed_widgets(canto_canvas::shadcn::DARK),
            model: Model {
                page,
                ..Default::default()
            },
            last: Instant::now(),
            redraw: false,
            command: false,
        }
    }
}
impl Scene for Gallery {
    fn render(&mut self, gpu: &Gpu, target: &wgpu::Texture, scale: f32) {
        let now = Instant::now();
        if self.model.page == 0 && self.model.enabled {
            self.model.angle = (self.model.angle
                + (now - self.last).as_secs_f32().min(0.05) * 0.32)
                % std::f32::consts::TAU;
        }
        self.last = now;
        self.model.dirty = false;
        let old = self.model.page;
        let updated = self.widgets.has_pending_input();
        self.canvas.frame(gpu, target, scale, |c, r| {
            self.ui.layout(r.w, r.h);
            self.ui.draw(c, |c, el| {
                self.widgets.draw(c, el.bounds, |p| self.model.draw(p))
            });
        });
        self.redraw = updated || self.model.dirty || self.model.page != old;
    }
    fn animating(&self) -> bool {
        self.redraw
            || self.model.note.is_some()
            || (self.model.page == 0 && self.model.enabled)
            || (self.model.page == 2
                && self
                    .model
                    .files
                    .as_ref()
                    .is_some_and(|f| f.grid.rows.is_moving()))
    }
    fn event(&mut self, w: &Window, e: WindowEvent) {
        let m = &mut self.model;
        if let WindowEvent::ModifiersChanged(mods) = &e {
            self.command = if cfg!(target_os = "macos") {
                mods.state().super_key()
            } else {
                mods.state().control_key()
            };
        }
        if matches!(e, WindowEvent::Focused(false)) {
            self.command = false;
        }
        if matches!(e,WindowEvent::MouseInput{button:MouseButton::Right,state,..} if state.is_pressed())
        {
            self.widgets.clear_focus();
            m.name.focus(w, false);
            m.code.focus(w, false);
            m.query.focus(w, false);
            m.context = Some(self.widgets.cursor());
            m.show_palette = false;
            w.request_redraw();
            return;
        }
        if let WindowEvent::KeyboardInput { event, .. } = &e
            && event.state.is_pressed()
        {
            if (m.show_palette || m.context.is_some())
                && let Key::Named(key) = event.logical_key
            {
                m.commands.filter(if m.show_palette {
                    m.query.document.text()
                } else {
                    ""
                });
                if key == NamedKey::Enter {
                    if let Some(i) = m.commands.current() {
                        m.query.focus(w, false);
                        m.command(i);
                        self.widgets.clear_focus();
                    }
                    w.request_redraw();
                    return;
                }
                if m.commands.navigate(key) {
                    w.request_redraw();
                    return;
                }
            }
            if event.logical_key == Key::Named(NamedKey::Escape) {
                m.show_palette = false;
                m.context = None;
                self.widgets.clear_focus();
                m.query.focus(w, false);
            } else if (event.logical_key == Key::Character("/".into())
                && !m.code.focused()
                && !m.name.focused()
                || self.command && matches!(event.logical_key.as_ref(), Key::Character("k" | "K")))
                && !m.show_palette
            {
                self.widgets.clear_focus();
                m.show_palette = true;
                m.context = None;
                m.query.focus(w, true);
                w.request_redraw();
                return;
            }
        }
        let editor = if m.show_palette {
            Some(&mut m.query)
        } else if m.context.is_some() || self.widgets.is_open() {
            None
        } else if m.page == 0 {
            Some(&mut m.name)
        } else if m.page == 1 {
            Some(&mut m.code)
        } else {
            None
        };
        if let Some(input) = editor
            && input.event(&self.canvas, w, &e)
        {
            self.widgets.clear_focus();
            return;
        }
        if let WindowEvent::MouseWheel { delta, .. } = &e
            && m.page == 2
            && let Some(files) = m.files.as_mut()
        {
            let r = m.file_area;
            let (x, y) = self.widgets.cursor();
            if x >= r.x && x < r.x + r.w && y >= r.y && y < r.y + r.h {
                let dy = match delta {
                    MouseScrollDelta::LineDelta(_, y) => -*y * 36.,
                    MouseScrollDelta::PixelDelta(d) => -d.to_logical::<f32>(w.scale_factor()).y,
                };
                files.grid.rows.scroll(dy);
                w.request_redraw();
            }
        }
        let used = self.widgets.event(w, &e);
        if !used
            && matches!(e,WindowEvent::MouseInput{button:MouseButton::Left,state,..} if state.is_pressed())
        {
            m.show_palette = false;
            m.context = None;
        }
    }
    fn wake(&mut self, w: &Window) -> Option<Instant> {
        let m = &mut self.model;
        if m.show_palette {
            m.query.synchronize_ime(w)
        } else if m.page == 0 {
            m.name.synchronize_ime(w)
        } else if m.page == 1 {
            m.code.synchronize_ime(w)
        }
        None
    }
}
fn main() {
    let mut args = std::env::args().skip(1);
    if let Some(path) = args.next() {
        let tab = match args.next().as_deref() {
            Some("editor") => 1,
            Some("files") => 2,
            _ => 0,
        };
        snapshot(path, 1160, 740, 1., |gpu| Gallery::new(gpu, tab)).unwrap();
    } else {
        window::run("Canto Canvas · Widget Gallery", |gpu| Gallery::new(gpu, 0)).unwrap()
    }
}
