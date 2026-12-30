//! A keyboard-operated native app chooser. The snapshot uses only built-in
//! sample names. Search input is never executed or passed to a shell.
use canto_canvas::desktop::global_hotkey::{
    self, GlobalHotKeyEvent, GlobalHotKeyManager, HotKeyState,
    hotkey::{Code, HotKey, Modifiers},
};
use canto_canvas::{
    editor::Editor,
    paint::*,
    panel::{self, Backdrop, HitRegion, Panel},
    snapshot,
    ui::Ui,
    window::{self, Gpu, Scene},
};
use std::{
    fs,
    path::{Path, PathBuf},
    process::Command,
    time::{Duration, Instant},
};
use winit::{
    event::{ElementState, MouseButton, WindowEvent},
    keyboard::{Key, NamedKey},
    window::Window,
};

const XML: &str = include_str!("launcher.ui");
const ROW: f32 = 50.;
const VISIBLE: usize = 6;
struct Entry {
    name: String,
    path: PathBuf,
    native: bool,
}
fn entries(snapshot: bool) -> Vec<Entry> {
    let exe = std::env::current_exe().unwrap_or_default();
    let root = exe.parent().unwrap_or(Path::new("."));
    let mut apps = vec![];
    for (name, bin) in [
        ("Canto Studio", "canto-studio"),
        ("Motion Studio", "canto-canvas"),
        ("Kinetic Bloom", "motion"),
        ("Color Atlas", "list"),
        ("Widget Gallery", "gallery"),
        ("Aurora", "shader"),
        ("Color Studies", "visual"),
        ("Canto Float", "floating"),
        ("Wave Deck", "player"),
        ("Dashboard", "dashboard"),
        ("Code Studio", "code"),
        ("Workbench", "workbench"),
    ] {
        let file = format!("{bin}{}", std::env::consts::EXE_SUFFIX);
        let path = [root.join(&file), root.join("..").join(&file)]
            .into_iter()
            .find(|p| p.is_file());
        let bundle = root
            .ancestors()
            .nth(2)
            .filter(|path| path.extension().is_some_and(|ext| ext == "app"))
            .and_then(Path::parent)
            .map(|dir| {
                dir.join(match bin {
                    "canto-canvas" => "Canto Canvas.app".to_owned(),
                    "canto-studio" => "Canto Studio.app".to_owned(),
                    "gallery" => "Canto Gallery.app".to_owned(),
                    "code" => "Canto Code.app".to_owned(),
                    "floating" => "Canto Float.app".to_owned(),
                    _ => format!("Canto {name}.app"),
                })
            })
            .filter(|b| b.is_dir());
        if let Some(bundle) = bundle {
            apps.push(Entry {
                name: name.into(),
                path: bundle,
                native: true,
            });
        } else if snapshot || path.is_some() {
            apps.push(Entry {
                name: name.into(),
                path: path.unwrap_or_default(),
                native: false,
            });
        }
    }
    if snapshot {
        return apps;
    }
    #[cfg(target_os = "macos")]
    let (dirs, suffix) = (
        vec![
            PathBuf::from("/Applications"),
            PathBuf::from("/System/Applications"),
        ],
        "app",
    );
    #[cfg(target_os = "windows")]
    let (dirs, suffix) = (
        ["ProgramData", "APPDATA"]
            .iter()
            .filter_map(std::env::var_os)
            .map(|p| PathBuf::from(p).join("Microsoft/Windows/Start Menu/Programs"))
            .collect::<Vec<_>>(),
        "lnk",
    );
    #[cfg(not(any(target_os = "windows", target_os = "macos")))]
    let (dirs, suffix) = (vec![PathBuf::from("/usr/share/applications")], "desktop");
    let n = apps.len();
    for dir in dirs {
        for f in fs::read_dir(dir).into_iter().flatten().flatten() {
            let path = f.path();
            if path.extension().and_then(|s| s.to_str()) != Some(suffix) {
                continue;
            }
            let name = path.file_stem().unwrap().to_string_lossy().to_string();
            if !name.starts_with('.') {
                apps.push(Entry {
                    name,
                    path,
                    native: true,
                });
            }
        }
    }
    apps[n..].sort_by_key(|e| e.name.to_lowercase());
    apps
}
impl Entry {
    fn launch(&self) -> std::io::Result<()> {
        let mut cmd = if !self.native {
            Command::new(&self.path)
        } else {
            #[cfg(target_os = "macos")]
            let mut c = Command::new("/usr/bin/open");
            #[cfg(target_os = "windows")]
            let mut c = Command::new("explorer.exe");
            #[cfg(not(any(target_os = "windows", target_os = "macos")))]
            let mut c = {
                let mut cmd = Command::new("gio");
                cmd.arg("launch");
                cmd
            };
            c.arg(&self.path);
            c
        };
        let mut child = cmd.spawn()?;
        std::thread::spawn(move || {
            let _ = child.wait();
        });
        Ok(())
    }
}
struct Shortcut(GlobalHotKeyManager, HotKey);
impl Shortcut {
    fn create() -> Result<Self, global_hotkey::Error> {
        let manager = GlobalHotKeyManager::new()?;
        let key = HotKey::new(Some(Modifiers::CONTROL | Modifiers::SHIFT), Code::Space);
        manager.register(key)?;
        Ok(Self(manager, key))
    }
    fn pressed(&self) -> bool {
        GlobalHotKeyEvent::receiver()
            .try_iter()
            .any(|e| e.id() == self.1.id() && e.state() == HotKeyState::Pressed)
    }
}
impl Drop for Shortcut {
    fn drop(&mut self) {
        let _ = self.0.unregister(self.1);
    }
}
struct Launcher {
    canvas: Canvas,
    ui: Ui,
    editor: Editor,
    apps: Vec<Entry>,
    matches: Vec<usize>,
    selected: usize,
    pointer: (f32, f32),
    shortcut: Option<Shortcut>,
    message: String,
    hit: HitRegion,
    pass: bool,
    opened: Instant,
    leaving: Option<Instant>,
    hidden: bool,
    exiting: bool,
    smoke: bool,
    snap: Option<Instant>,
    material: Backdrop,
}
impl Launcher {
    fn new(gpu: &Gpu, still: bool, material: Backdrop) -> Self {
        let mut editor = Editor::new("", false);
        editor.placeholder = "Search apps and Canto demos".into();
        let apps = entries(still);
        let mut ui = Ui::parse(
            XML,
            &canto_canvas::shadcn::DARK.application(include_str!("launcher.css")),
        )
        .unwrap();
        ui.layout(620., 428.);
        Self {
            canvas: Canvas::new(gpu),
            ui,
            editor,
            matches: (0..apps.len()).collect(),
            apps,
            selected: 0,
            pointer: (-1., -1.),
            shortcut: None,
            message: String::new(),
            hit: Default::default(),
            pass: !still,
            opened: Instant::now() - Duration::from_secs(1),
            leaving: None,
            hidden: false,
            exiting: false,
            smoke: std::env::args_os().any(|s| s == "--smoke"),
            snap: None,
            material,
        }
    }
    fn first(&self) -> usize {
        self.selected.saturating_sub(VISIBLE - 1)
    }
    fn filter(&mut self) {
        let q = self.editor.document.text().trim().to_lowercase();
        self.matches = (0..self.apps.len())
            .filter(|&i| self.apps[i].name.to_lowercase().contains(&q))
            .collect();
        self.matches
            .sort_by_key(|&i| !self.apps[i].name.to_lowercase().starts_with(&q));
        self.selected = 0;
        self.message.clear();
    }
    fn dismiss(&mut self, w: &Window) {
        self.leaving = Some(Instant::now());
        w.request_redraw()
    }
    fn invoke(&mut self, w: &Window) {
        if let Some(&i) = self.matches.get(self.selected) {
            match self.apps[i].launch() {
                Ok(()) => self.dismiss(w),
                Err(e) => self.message = e.to_string(),
            }
        }
        w.request_redraw()
    }
    fn pick(&self) -> Option<usize> {
        let r = self.ui.get("results")?.bounds;
        let (x, y) = self.pointer;
        if x < r.x || x > r.x + r.w || y < r.y || y > r.y + r.h {
            return None;
        }
        let row = ((y - r.y) / ROW) as usize;
        let i = self.first() + row;
        (row < VISIBLE && i < self.matches.len()).then_some(i)
    }
}
fn text(c: &mut Canvas, r: Rect, value: &str, color: &str, size: f32, align: Align) {
    c.text(
        r,
        value,
        c.font(Color::hex(color), size, 540., false),
        align,
    )
}
impl Scene for Launcher {
    fn mounted(&mut self, w: &Window) {
        if std::env::args().any(|s| s == "--hotkey") {
            match Shortcut::create() {
                Ok(s) => self.shortcut = Some(s),
                Err(e) => self.message = format!("Shortcut unavailable: {e}"),
            }
        }
        match self.material.apply(w, 22.) {
            Ok(material) => eprintln!("Canto Launch backdrop: {material:?}"),
            Err(e) => self.message = e,
        }
        panel::place(w);
        self.editor.focus(w, true);
        self.opened = Instant::now();
    }
    fn wake(&mut self, w: &Window) -> Option<Instant> {
        let now = Instant::now();
        if self.smoke && self.opened.elapsed() >= Duration::from_millis(500) {
            self.exiting = true;
            w.request_redraw();
        }
        if self.shortcut.as_ref().is_some_and(Shortcut::pressed) {
            if self.hidden {
                panel::place(w);
                self.hidden = false;
                self.opened = now;
                w.set_visible(true);
                w.focus_window();
                self.editor.focus(w, true);
                w.request_redraw()
            } else {
                self.dismiss(w)
            }
        }
        if self.snap.is_some_and(|t| now >= t) {
            self.snap = None;
            panel::snap(w, 18.)
        }
        if self.leaving.is_some_and(|t| t.elapsed().as_millis() >= 130) && self.shortcut.is_some() {
            self.leaving = None;
            self.hidden = true;
            w.set_visible(false)
        }
        let mut next = self
            .shortcut
            .as_ref()
            .map(|_| now + Duration::from_millis(45));
        if !self.hidden {
            self.editor.synchronize_ime(w);
            let extent = w.inner_size().to_logical::<f32>(w.scale_factor());
            if self.pass {
                let poll = self.hit.poll(w, |x, y| {
                    let dx = (x - extent.width * 0.5).abs() - extent.width * 0.5 + 22.;
                    let dy = (y - extent.height * 0.5).abs() - extent.height * 0.5 + 22.;
                    dx.max(0.).hypot(dy.max(0.)) <= 22.
                });
                next = next.into_iter().chain(poll).min()
            }
        }
        if self.smoke {
            return Some(now + Duration::from_millis(35));
        }
        next.into_iter().chain(self.snap).min()
    }
    fn should_close(&self) -> bool {
        self.exiting
            || (self.shortcut.is_none()
                && self.leaving.is_some_and(|t| t.elapsed().as_millis() >= 130))
    }
    fn animating(&self) -> bool {
        !self.hidden && (self.opened.elapsed().as_millis() < 200 || self.leaving.is_some())
    }
    fn event(&mut self, w: &Window, e: WindowEvent) {
        if let WindowEvent::KeyboardInput { event, .. } = &e
            && event.state.is_pressed()
        {
            match event.logical_key {
                Key::Named(NamedKey::Escape) => {
                    self.dismiss(w);
                    return;
                }
                Key::Named(NamedKey::Enter) => {
                    self.invoke(w);
                    return;
                }
                Key::Named(NamedKey::ArrowDown) => {
                    self.selected = (self.selected + 1).min(self.matches.len().saturating_sub(1));
                    w.request_redraw();
                    return;
                }
                Key::Named(NamedKey::ArrowUp) => {
                    self.selected = self.selected.saturating_sub(1);
                    w.request_redraw();
                    return;
                }
                _ => (),
            }
        }
        if let WindowEvent::CursorMoved { position, .. } = e {
            let p = position.to_logical::<f32>(w.scale_factor());
            self.pointer = (p.x, p.y);
            if let Some(row) = self.pick() {
                self.selected = row;
                w.request_redraw()
            }
        }
        if let WindowEvent::MouseInput {
            button: MouseButton::Left,
            state: ElementState::Pressed,
            ..
        } = e
        {
            if let Some(row) = self.pick() {
                self.selected = row;
                self.invoke(w);
                return;
            }
            if self.pointer.0 > 561. && self.pointer.1 < 66. {
                self.exiting = true;
                return;
            }
            if self.pointer.1 >= 385. {
                let _ = w.drag_window();
                return;
            }
        }
        if let WindowEvent::Moved(_) = e {
            self.snap = Some(Instant::now() + Duration::from_millis(140))
        }
        let version = self.editor.document.revision();
        self.editor.event(&self.canvas, w, &e);
        if self.editor.document.revision() != version {
            self.filter();
            w.request_redraw()
        }
    }
    fn render(&mut self, gpu: &Gpu, target: &wgpu::Texture, scale: f32) {
        let progress = self.leaving.map_or_else(
            || (self.opened.elapsed().as_secs_f32() / 0.18).min(1.),
            |t| (1. - t.elapsed().as_secs_f32() / 0.13).max(0.),
        );
        let first = self.first();
        self.canvas.transparent_frame(gpu, target, scale, |c, r| {
            self.ui.layout(r.w, r.h);
            c.vg.save();
            c.vg.translate(0., 10. * (1. - progress));
            if progress < 1. {
                let _ =
                    c.vg.begin_layer(&femtovg::LayerEffects::new().with_opacity(progress));
            }
            self.ui.draw(c, |c, el| {
                let b = el.bounds;
                match el.id.as_str() {
                    "search" => {
                        let mut path = canto_canvas::paint::Path::new();
                        path.circle(b.x + 25., b.y + 24., 7.5);
                        path.move_to(b.x + 30., b.y + 30.);
                        path.line_to(b.x + 36., b.y + 36.);
                        let mut p = Paint::color(Color::hex("d9caff"));
                        p.set_line_width(2.);
                        c.vg.stroke_path(&path, &p);
                        self.editor
                            .draw(c, Rect::new(b.x + 40., b.y, b.w - 96., b.h));
                        text(
                            c,
                            Rect::new(b.x + b.w - 54., b.y, 54., b.h),
                            "×",
                            "e7dfff",
                            22.,
                            Align::Center,
                        );
                    }
                    "results" => {
                        if self.matches.is_empty() {
                            text(c, b, "No matches", "d2cedf", 15., Align::Center)
                        }
                        for (row, &index) in
                            self.matches.iter().skip(first).take(VISIBLE).enumerate()
                        {
                            let e = &self.apps[index];
                            let selected = row + first == self.selected;
                            let y = b.y + row as f32 * ROW;
                            let r = Rect::new(b.x, y, b.w, ROW - 2.);
                            if selected {
                                c.rect(
                                    r,
                                    10.,
                                    &Paint::linear_gradient(
                                        b.x,
                                        y,
                                        b.x + b.w,
                                        y,
                                        Color::hex("534282"),
                                        Color::hex("38314f"),
                                    ),
                                );
                            }
                            let color =
                                ["ffb582", "c3a6ff", "ff84ad", "80dacd", "a7baff"][index % 5];
                            c.rect(
                                Rect::new(b.x + 10., y + 8., 32., 32.),
                                9.,
                                &Paint::color(Color::hex(color)),
                            );
                            text(
                                c,
                                Rect::new(b.x + 10., y + 8., 32., 32.),
                                &e.name.chars().take(1).collect::<String>(),
                                "261b37",
                                16.,
                                Align::Center,
                            );
                            text(
                                c,
                                Rect::new(b.x + 57., y, 380., 48.),
                                &e.name.chars().take(39).collect::<String>(),
                                "f8f6ff",
                                15.,
                                Align::Left,
                            );
                            text(
                                c,
                                Rect::new(b.x + b.w - 115., y, 95., 48.),
                                if selected {
                                    "Open  ↵"
                                } else if e.native {
                                    "Application"
                                } else {
                                    "Canto"
                                },
                                "c8bfdf",
                                12.,
                                Align::Right,
                            );
                        }
                    }
                    "footer" => {
                        text(
                            c,
                            Rect::new(b.x + 10., b.y, b.w - 20., b.h),
                            "Canto Launch",
                            "f8f5ff",
                            13.,
                            Align::Left,
                        );
                        let status = if !self.message.is_empty() {
                            self.message.as_str()
                        } else if self.shortcut.is_some() {
                            "Ctrl + Shift + Space     Toggle"
                        } else {
                            "↑ ↓   Navigate      Enter   Open      Esc   Close"
                        };
                        text(
                            c,
                            Rect::new(b.x + 190., b.y, b.w - 202., b.h),
                            &status.chars().take(52).collect::<String>(),
                            "b6afca",
                            12.,
                            Align::Right,
                        );
                    }
                    _ => (),
                }
            });
            if progress < 1. {
                c.vg.end_layer()
            }
            c.vg.restore()
        });
    }
}
fn main() {
    let mut args = std::env::args_os().skip(1);
    if args.next().as_deref() == Some(std::ffi::OsStr::new("--snapshot")) {
        snapshot(args.next().unwrap(), 620, 428, 1., |g| {
            Launcher::new(g, true, Backdrop::Clear)
        })
        .unwrap();
        return;
    }
    let spec = Panel::from_ui(XML).unwrap();
    let material = if std::env::args().any(|a| a == "--blur") {
        Backdrop::Blur
    } else {
        spec.backdrop
    };
    window::run_windows(vec![spec.attributes], |g, _| {
        Launcher::new(g, false, material)
    })
    .unwrap()
}
