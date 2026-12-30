//! A local, single-window source browser with in-memory sample documents.
use canto_canvas::{
    editor::{Analysis, Editor, FileItem, Language, SourceFile, Workspace},
    paint::*,
    snapshot,
    widgets::{Panel, Widgets},
    window::{self, Gpu, Scene},
};
use std::{collections::HashMap, path::PathBuf, time::Instant};
use winit::{
    event::{MouseButton, MouseScrollDelta, WindowEvent},
    keyboard::{Key, ModifiersState, NamedKey},
    window::Window,
};

const DEMOS: [&str; 3] = ["spectrum.rs", "guide.md", "large.txt"];
const GUIDE: &str = "# Canto Code\n\nEdit the **Rust palette** or this *Markdown* guide.\nTry `Alt + click` for multiple carets.\n\n## Find and replace\n\nType a literal in the first input. Find wraps after the final match.\nChoose All to change every occurrence, then Undo to restore the text.\n\n## Files\n\nThe built-in documents stay in memory. Start with --workspace PATH\nto browse a trusted folder. Save writes the selected file explicitly.\n";
fn field(hint: &str) -> Editor {
    let mut e = Editor::new("", false);
    e.placeholder = hint.into();
    e
}
fn inside(r: Rect, (x, y): (f32, f32)) -> bool {
    x >= r.x && y >= r.y && x < r.x + r.w && y < r.y + r.h
}
fn small(p: &mut Panel<'_>, r: Rect, label: &str) {
    p.text(r, label, p.theme.muted, 12., Align::Left)
}
struct Buffer {
    file: Option<SourceFile>,
    editor: Editor,
    analysis: Analysis,
    stamp: u64,
}
impl Buffer {
    fn new(file: Option<SourceFile>, sample: &str, language: Language) -> Self {
        let text = file.as_ref().map_or(sample, SourceFile::text);
        let mut editor = Editor::new(text, true);
        editor.line_numbers = true;
        let mut analysis = Analysis::new(language).expect("bundled Rust grammar must compile");
        analysis.sync(&editor.document);
        Self {
            file,
            editor,
            analysis,
            stamp: 0,
        }
    }
    fn sync(&mut self) {
        if self.stamp != self.editor.document.revision() {
            self.analysis.sync(&self.editor.document);
            self.stamp = self.editor.document.revision();
        }
    }
    fn dirty(&self) -> bool {
        self.file.as_ref().map_or(self.stamp > 0, |file| {
            file.text() != self.editor.document.text()
        })
    }
}
struct Desk {
    workspace: Option<Workspace>,
    path: PathBuf,
    dir: PathBuf,
    entries: Vec<FileItem>,
    open: Buffer,
    background: HashMap<PathBuf, Buffer>,
    search: Editor,
    replace: Editor,
    message: String,
    list_bounds: Rect,
    first: usize,
    completions: bool,
    popup: Rect,
    changed: bool,
    outline: usize,
    outline_rect: Rect,
}
impl Desk {
    fn new(workspace: Option<Workspace>) -> Self {
        let mut s = Self {
            entries: vec![],
            dir: PathBuf::new(),
            workspace,
            path: DEMOS[0].into(),
            open: Buffer::new(None, include_str!("spectrum.rs"), Language::Rust),
            background: HashMap::new(),
            search: field("Find"),
            replace: field("Replace with"),
            message: String::new(),
            list_bounds: Rect::default(),
            first: 0,
            completions: false,
            popup: Rect::default(),
            changed: false,
            outline: 0,
            outline_rect: Rect::default(),
        };
        if s.workspace.is_some() {
            s.path = PathBuf::new();
            s.open = Buffer::new(None, "", Language::Plain);
            s.browse(PathBuf::new());
            s.message = "Choose a text file in the sidebar".into();
        } else {
            s.entries = DEMOS
                .iter()
                .map(|s| FileItem {
                    relative: s.into(),
                    directory: false,
                    bytes: 0,
                })
                .collect();
            s.search.document.insert("hue");
            s.replace.document.insert("angle");
            s.open.editor.document.find("hue", false);
        }
        s
    }
    fn browse(&mut self, dir: PathBuf) {
        let Some(w) = &self.workspace else { return };
        match w.list(&dir) {
            Ok(entries) => {
                self.entries = entries;
                self.dir = dir;
                self.first = 0;
                self.message.clear()
            }
            Err(e) => self.message = e.to_string(),
        }
        self.changed = true;
    }
    fn open(&mut self, index: usize) {
        let file = &self.entries[index];
        let path = file.relative.clone();
        if file.directory {
            self.browse(path);
            return;
        }
        if path == self.path {
            return;
        }
        let next = if let Some(buf) = self.background.remove(&path) {
            buf
        } else if let Some(w) = &self.workspace {
            match w.open(&path) {
                Ok(file) => {
                    let lang = file.language();
                    Buffer::new(Some(file), "", lang)
                }
                Err(e) => {
                    self.message = e.to_string();
                    return;
                }
            }
        } else {
            match index {
                0 => Buffer::new(None, include_str!("spectrum.rs"), Language::Rust),
                1 => Buffer::new(None, GUIDE, Language::Markdown),
                _ => Buffer::new(
                    None,
                    "line of text\n".repeat(100_000).trim_end(),
                    Language::Plain,
                ),
            }
        };
        let old = std::mem::replace(&mut self.open, next);
        let previous = std::mem::replace(&mut self.path, path);
        if !previous.as_os_str().is_empty() {
            self.background.insert(previous, old);
        }
        self.outline = 0;
        self.completions = false;
        self.message.clear();
        self.changed = true;
    }
    fn save(&mut self) {
        self.message = match self.open.file.as_mut() {
            Some(f) => match f.save(self.open.editor.document.text()) {
                Ok(()) => "Saved".into(),
                Err(e) => e.to_string(),
            },
            None => "The sample stays in memory".into(),
        };
    }
    fn find(&mut self, reverse: bool) {
        let found = self
            .open
            .editor
            .document
            .find(self.search.document.text(), reverse);
        self.message = if found {
            "Selected match"
        } else {
            "No matching text"
        }
        .into();
        self.open.editor.reveal_caret()
    }
    fn replace(&mut self, all: bool) {
        let query = self.search.document.text();
        if query.is_empty() {
            self.message = "Enter a search term".into();
            return;
        }
        let value = self.replace.document.text();
        let d = &mut self.open.editor.document;
        let count = if all {
            d.replace_all(query, value)
        } else if d.selected_text() == query || d.find(query, false) {
            d.clear_secondary();
            d.insert(value);
            1
        } else {
            0
        };
        self.message = format!("{count} replaced");
        self.open.editor.reveal_caret()
    }
    fn complete(&mut self) {
        let d = &self.open.editor.document;
        self.completions = !self.open.analysis.suggestions(d).is_empty();
        self.message = if self.completions {
            "Choose a suggestion"
        } else {
            "Type a known identifier prefix first"
        }
        .into();
    }
    fn sidebar(&mut self, p: &mut Panel<'_>, r: Rect) {
        p.fill(r, 0., Color::hex(canto_canvas::shadcn::DARK.background));
        let x = r.x + 16.;
        let w = r.w - 32.;
        let header = Rect::new(x, r.y + 12., w, 32.);
        small(
            p,
            header,
            if self.workspace.is_some() {
                "WORKSPACE"
            } else {
                "SAMPLE FILES"
            },
        );
        if !self.dir.as_os_str().is_empty()
            && p.button(
                20,
                Rect {
                    x: x + w - 48.,
                    w: 48.,
                    ..header
                },
                "Up",
            )
        {
            self.browse(
                self.dir
                    .parent()
                    .unwrap_or_else(|| std::path::Path::new(""))
                    .to_owned(),
            );
        }
        let view = Rect::new(x, header.y + 40., w, r.h * 0.42 - 46.);
        self.list_bounds = view;
        let count = (view.h / 36.).floor() as usize;
        self.first = self.first.min(self.entries.len().saturating_sub(count));
        let mut open = None;
        for (row, (i, item)) in self
            .entries
            .iter()
            .enumerate()
            .skip(self.first)
            .take(count)
            .enumerate()
        {
            let name = item
                .relative
                .file_name()
                .unwrap_or_default()
                .to_string_lossy();
            let path = &item.relative;
            let dirty = if *path == self.path {
                self.open.dirty()
            } else {
                self.background.get(path).is_some_and(Buffer::dirty)
            };
            let label = format!(
                "{}{}{}",
                if item.directory { "▸ " } else { "" },
                name,
                if dirty { "  •" } else { "" }
            );
            if p.tree_row(
                1000 + i as u64,
                Rect::new(x, view.y + row as f32 * 36., w, 34.),
                0,
                &label,
                None,
                *path == self.path,
            ) {
                open = Some(i)
            }
        }
        if let Some(i) = open {
            self.open(i)
        }
        let y = view.y + view.h + 14.;
        p.divider(Rect::new(x, y, w, 1.));
        small(p, Rect::new(x, y + 10., w, 32.), "OUTLINE");
        let mut top = y + 46.;
        self.outline_rect = Rect::new(x, top, w, (r.y + r.h - top).max(1.));
        let sections = self.open.analysis.sections();
        if sections.is_empty() {
            small(
                p,
                Rect::new(x, top, w, 28.),
                if self.open.analysis.large_file_mode() {
                    "Visible lines only"
                } else {
                    "No sections"
                },
            )
        }
        let rows = (self.outline_rect.h / 34.) as usize;
        self.outline = self.outline.min(sections.len().saturating_sub(rows));
        for (i, section) in sections.iter().enumerate().skip(self.outline).take(rows) {
            let e = &mut self.open.editor;
            let foldable = section.lines.len() > 1;
            if foldable
                && p.icon_button(
                    100_000_000 + 2 * i as u64,
                    Rect::new(x, top, 28., 28.),
                    if e.is_folded(section.lines.start) {
                        "+"
                    } else {
                        "−"
                    },
                    "Fold or unfold",
                )
            {
                e.toggle_fold(section.lines.clone());
            }
            let selected = section.lines.contains(&e.document.row());
            if p.tree_row(
                100_000_001 + 2 * i as u64,
                Rect::new(x + 30., top, w - 30., 29.),
                0,
                &section.title,
                None,
                selected,
            ) {
                e.document
                    .move_to(e.document.line_range(section.lines.start).start, false);
                e.reveal_caret()
            }
            top += 34.;
        }
    }
    fn draw(&mut self, p: &mut Panel<'_>) {
        let r = p.area;
        let x = r.x + 24.;
        let top = Rect::new(x, r.y + 15., 190., 36.);
        p.canvas.text(
            top,
            "Canto Code",
            p.canvas.font(p.theme.ink, 29., 400., true),
            Align::Left,
        );
        p.badge(
            Rect::new(x + 169., r.y + 20., 130., 26.),
            if self.workspace.is_some() {
                "Workspace"
            } else {
                "In memory"
            },
            Color::hex("8ae5be"),
        );
        let tool = |right, width| Rect::new(r.x + r.w - 24. - right, r.y + 16., width, 34.);
        if p.button(1, tool(353., 76.), "Undo") {
            self.open.editor.document.undo();
            self.open.editor.reveal_caret()
        }
        if p.button(2, tool(269., 76.), "Redo") {
            self.open.editor.document.redo();
            self.open.editor.reveal_caret()
        }
        if p.button(3, tool(185., 106.), "Complete") {
            self.complete()
        }
        if self.open.file.is_some() {
            if p.primary(4, tool(71., 71.), "Save") {
                self.save()
            }
        } else if p.primary(4, tool(71., 71.), "Copy") {
            self.message = match arboard::Clipboard::new()
                .and_then(|mut clip| clip.set_text(self.open.editor.document.text().to_string()))
            {
                Ok(()) => "Copied document".into(),
                Err(e) => e.to_string(),
            };
        }
        self.open.sync();
        let side = Rect::new(r.x, r.y + 66., 230., r.h - 108.);
        p.divider(Rect::new(r.x, side.y - 1., r.w, 1.));
        self.sidebar(p, side);
        let area = Rect::new(
            side.x + side.w + 20.,
            side.y + 12.,
            r.w - side.w - 40.,
            side.h - 28.,
        );
        let lang = match self.open.analysis.language() {
            Language::Rust => "Rust",
            Language::Markdown => "Markdown",
            Language::Plain => "Text",
        };
        let title = if self.path.as_os_str().is_empty() {
            "No file selected".into()
        } else {
            self.path.to_string_lossy()
        };
        p.label(
            Rect {
                w: area.w - 150.,
                h: 34.,
                ..area
            },
            &title,
        );
        p.text(
            Rect { h: 34., ..area },
            lang,
            p.theme.accent,
            13.,
            Align::Right,
        );
        let y = area.y + 43.;
        let w = (area.w - 274.) * 0.5;
        p.text_input(Rect::new(area.x, y, w, 36.), &mut self.search);
        p.text_input(Rect::new(area.x + w + 8., y, w, 36.), &mut self.replace);
        let slot = |right, width| Rect::new(area.x + area.w - right, y, width, 36.);
        if p.button(10, slot(258., 74.), "Find") {
            self.find(false)
        }
        if p.button(11, slot(176., 95.), "Replace") {
            self.replace(false)
        }
        if p.button(12, slot(73., 73.), "All") {
            self.replace(true)
        }
        self.open.sync();
        let bounds = Rect {
            y: y + 50.,
            h: area.h - 93.,
            ..area
        };
        let e = &mut self.open.editor;
        let a = &self.open.analysis;
        e.draw_styled(p.canvas, bounds, |i, text| a.spans(i, text));
        if self.completions {
            let mut top = bounds.y + 8.;
            let mut choice = None;
            let suggestions = a.suggestions(&e.document);
            self.popup = Rect::new(
                bounds.x + bounds.w - 215.,
                top,
                203.,
                suggestions.len() as f32 * 34.,
            );
            for (i, word) in suggestions.iter().enumerate() {
                if p.button(
                    500 + i as u64,
                    Rect::new(bounds.x + bounds.w - 215., top, 203., 32.),
                    word,
                ) {
                    choice = Some(*word)
                }
                top += 34.;
            }
            if let Some(word) = choice {
                Analysis::complete(&mut e.document, word);
                e.reveal_caret();
                self.completions = false;
                self.changed = true;
                self.message = "Completed".into();
            }
        }
        let d = &e.document;
        let footer = Rect::new(x, r.y + r.h - 41., r.w - 48., 40.);
        let info = format!(
            "Ln {}   Col {}   ·   {} lines   ·   {} caret(s)",
            d.row() + 1,
            d.column() + 1,
            d.line_count(),
            d.caret_count()
        );
        small(
            p,
            Rect {
                w: footer.w * 0.5,
                ..footer
            },
            &info,
        );
        let message = if self.message.is_empty() {
            "Alt + click for multiple carets    ·    F3 to find"
        } else {
            &self.message
        };
        p.text(
            Rect {
                x: footer.x + footer.w * 0.5,
                w: footer.w * 0.5,
                ..footer
            },
            message,
            p.theme.muted,
            12.,
            Align::Right,
        );
    }
}
struct Code {
    desk: Desk,
    canvas: Canvas,
    widgets: Widgets,
    mods: ModifiersState,
    follow: bool,
}
impl Code {
    fn new(gpu: &Gpu, workspace: Option<Workspace>) -> Self {
        Self {
            desk: Desk::new(workspace),
            canvas: Canvas::new(gpu),
            widgets: canto_canvas::design::themed_widgets(canto_canvas::shadcn::DARK),
            mods: ModifiersState::empty(),
            follow: false,
        }
    }
}
impl Scene for Code {
    fn render(&mut self, gpu: &Gpu, target: &wgpu::Texture, scale: f32) {
        let input = self.widgets.has_pending_input();
        self.desk.changed = false;
        self.canvas.frame(gpu, target, scale, |c, r| {
            c.rect(
                r,
                0.,
                &Paint::color(Color::hex(canto_canvas::shadcn::DARK.background)),
            );
            self.widgets.draw(c, r, |p| self.desk.draw(p));
        });
        self.follow = self.desk.changed || input;
    }
    fn animating(&self) -> bool {
        self.follow
    }
    fn event(&mut self, w: &Window, event: WindowEvent) {
        let m = &mut self.desk;
        if let WindowEvent::ModifiersChanged(mods) = &event {
            self.mods = mods.state()
        }
        if let WindowEvent::KeyboardInput { event: key, .. } = &event
            && key.state.is_pressed()
            && !key.repeat
        {
            let command = if cfg!(target_os = "macos") {
                self.mods.super_key()
            } else {
                self.mods.control_key()
            };
            match key.logical_key.as_ref() {
                Key::Character("s" | "S") if command => m.save(),
                Key::Character("f" | "F") if command => {
                    m.open.editor.focus(w, false);
                    m.replace.focus(w, false);
                    m.search.focus(w, true);
                    m.search.document.select_all();
                }
                Key::Named(NamedKey::F3) => m.find(self.mods.shift_key()),
                Key::Named(NamedKey::Enter) if m.search.focused() => m.find(false),
                Key::Named(NamedKey::Space) if self.mods.control_key() => m.complete(),
                Key::Named(NamedKey::Escape) if m.completions => m.completions = false,
                _ => {
                    m.completions = false;
                    m.message.clear();
                    self.route(w, &event);
                    return;
                }
            }
            w.request_redraw();
            return;
        }
        if let WindowEvent::MouseWheel { delta, .. } = &event {
            let pos = self.widgets.cursor();
            let first = if inside(m.list_bounds, pos) {
                Some(&mut m.first)
            } else if inside(m.outline_rect, pos) {
                Some(&mut m.outline)
            } else {
                None
            };
            if let Some(start) = first {
                let scroll = match delta {
                    MouseScrollDelta::LineDelta(_, v) => -*v,
                    MouseScrollDelta::PixelDelta(v) => {
                        -v.to_logical::<f32>(w.scale_factor()).y * 0.1
                    }
                };
                *start =
                    start.saturating_add_signed((scroll.signum() * scroll.abs().ceil()) as isize);
                w.request_redraw();
                return;
            }
        }
        self.route(w, &event)
    }
    fn wake(&mut self, w: &Window) -> Option<Instant> {
        let m = &self.desk;
        for e in [&m.search, &m.replace, &m.open.editor] {
            e.synchronize_ime(w)
        }
        None
    }
}
impl Code {
    fn route(&mut self, w: &Window, event: &WindowEvent) {
        let m = &mut self.desk;
        if matches!(event,WindowEvent::MouseInput{button:MouseButton::Left,state,..} if state.is_pressed())
        {
            for e in [&mut m.search, &mut m.replace, &mut m.open.editor] {
                if e.focused() {
                    e.focus(w, false)
                }
            }
        }
        let popup_item = m.completions && inside(m.popup, self.widgets.cursor());
        if !popup_item
            && matches!(event,WindowEvent::MouseInput{button:MouseButton::Left,state,..}if state.is_pressed())
        {
            m.completions = false;
        }
        let mut consumed = false;
        for e in [&mut m.search, &mut m.replace, &mut m.open.editor] {
            if !(popup_item && matches!(event, WindowEvent::MouseInput { .. })) {
                consumed |= e.event(&self.canvas, w, event)
            }
        }
        if consumed {
            self.widgets.clear_focus();
        } else {
            self.widgets.event(w, event);
        }
    }
}
fn main() -> Result<(), Box<dyn std::error::Error>> {
    let mut args = std::env::args_os().skip(1);
    match args.next() {
        Some(flag) if flag == "--workspace" => {
            let root = args
                .next()
                .ok_or("--workspace expects a trusted directory")?;
            let workspace = Workspace::new(&root)?;
            window::run("Canto Code", |gpu| Code::new(gpu, Some(workspace.clone())))?
        }
        Some(flag) if flag == "--bench" => bench(),
        Some(file) => snapshot(file, 1160, 740, 1., |gpu| Code::new(gpu, None))?,
        None => window::run("Canto Code", |gpu| Code::new(gpu, None))?,
    }
    Ok(())
}
fn bench() {
    let mut desk = Desk::new(None);
    desk.open(2);
    let d = &mut desk.open.editor.document;
    assert_eq!(d.line_count(), 100_000);
    let mut times = vec![];
    for i in 0..140 {
        let start = Instant::now();
        d.move_to(d.line_range((i * 7919) % 100_000).start, false);
        d.insert("π");
        d.undo();
        if i >= 20 {
            times.push(start.elapsed().as_secs_f64() * 1e6)
        }
    }
    times.sort_by(f64::total_cmp);
    println!(
        "100k lines, UTF-8 insert + undo at changing rows, CPU only, 20 warmups, 120 samples, p50 {:.2} µs p95 {:.2} µs",
        times[59], times[113]
    );
}
