//! Canto Studio: a small visual editor built on the same renderer as its exports.
mod panels;
mod project;
use canto_canvas::{
    desktop::FileDialog,
    editor::Editor,
    paint::*,
    snapshot,
    ui::Ui,
    window::{self, Gpu, Scene},
};
use project::*;
use std::{
    fs,
    path::Path,
    time::{Duration, Instant},
};
use winit::{
    event::{ElementState, MouseButton, MouseScrollDelta, WindowEvent},
    keyboard::{Key, ModifiersState, NamedKey},
    window::Window,
};

#[derive(Clone, Copy, Debug)]
enum Tool {
    Select(usize),
    Eye(usize),
    Move,
    Resize,
    Add(bool),
    Color(usize),
    Field(usize),
    Seek,
    Play,
    Preview,
    Export,
    Open,
    Duplicate,
    Delete,
    Undo,
    Redo,
    Keyframe,
    Import,
    Reorder(bool),
    Size,
}
#[derive(Clone, Copy)]
struct Drag {
    tool: Tool,
    origin: (f32, f32),
    initial: Rect,
    value: f32,
}
struct Studio {
    project: Project,
    view: Ui,
    assets: Vec<Vec<u8>>,
    selected: usize,
    undo: Vec<(Project, usize)>,
    redo: Vec<(Project, usize)>,
    pointer: (f32, f32),
    drag: Option<Drag>,
    targets: Vec<(Rect, Tool)>,
    board: Rect,
    zoom: f32,
    timeline: Rect,
    time: u16,
    playing: Option<Instant>,
    preview: bool,
    compact: bool,
    editor: Editor,
    message: String,
    mods: ModifiersState,
    scroll: usize,
}
fn inside(r: Rect, (x, y): (f32, f32)) -> bool {
    x >= r.x && y >= r.y && x < r.x + r.w && y < r.y + r.h
}
impl Studio {
    fn new() -> Self {
        let project = Project::default();
        Self {
            view: project.view().unwrap(),
            project,
            selected: 0,
            assets: vec![],
            undo: vec![],
            redo: vec![],
            pointer: (-1., -1.),
            drag: None,
            targets: vec![],
            board: Rect::default(),
            zoom: 1.,
            timeline: Rect::default(),
            time: 0,
            playing: None,
            preview: false,
            compact: false,
            editor: Editor::new("", false),
            message: "Drag a layer to move it. Scrub a value to edit.".into(),
            mods: ModifiersState::empty(),
            scroll: 0,
        }
    }
    fn select(&mut self, i: usize) {
        self.selected = i;
        self.editor = Editor::new(
            self.project.layers[i].text.as_deref().unwrap_or_default(),
            false,
        );
    }
    fn checkpoint(&mut self) {
        if self.undo.len() == 64 {
            self.undo.remove(0);
        }
        self.undo.push((self.project.clone(), self.selected));
        self.redo.clear();
    }
    fn rebuild(&mut self) {
        match self.project.view() {
            Ok(v) => self.view = v,
            Err(e) => self.message = e,
        }
    }
    fn restore(&mut self, undo: bool) {
        let (from, to) = if undo {
            (&mut self.undo, &mut self.redo)
        } else {
            (&mut self.redo, &mut self.undo)
        };
        if let Some((doc, idx)) = from.pop() {
            to.push((std::mem::replace(&mut self.project, doc), self.selected));
            self.select(idx);
            self.rebuild()
        }
    }
    fn start(&mut self) {
        self.playing = if self.playing.is_some() {
            None
        } else {
            Some(Instant::now() - Duration::from_millis(self.time as u64 * 10))
        };
    }
    fn load(&mut self, c: &mut Canvas, path: &Path) -> Result<(), String> {
        let data = fs::read(path).map_err(|e| e.to_string())?;
        if path.extension().is_some_and(|p| p == "canto") {
            let project: Project = serde_json::from_slice(&data).map_err(|e| e.to_string())?;
            let view = project.view()?;
            let mut assets = vec![];
            if let Some(last) = project.layers.iter().filter_map(|l| l.asset).max() {
                if last >= 128 {
                    return Err("Invalid image index".into());
                }
                for i in 0..=last {
                    let bytes = fs::read(path.with_file_name(format!("asset{i}.png")))
                        .or_else(|_| fs::read(path.with_file_name(format!("asset{i}.svg"))))
                        .map_err(|e| e.to_string())?;
                    assets.push(bytes)
                }
            }
            for (i, bytes) in assets.iter().enumerate() {
                c.load_image(&format!("asset{i}"), bytes)?
            }
            self.assets = assets;
            self.project = project;
            self.view = view;
            self.select(0);
            self.undo.clear();
            self.redo.clear();
            self.scroll = 0;
        } else {
            let id = self.assets.len();
            if id >= 128 || self.project.layers.len() >= 128 {
                return Err("Layer or asset limit reached".into());
            }
            c.load_image(&format!("asset{id}"), &data)?;
            self.checkpoint();
            self.assets.push(data);
            let mut layer = Layer::new("Image", [192., 120., 256., 180.], COLORS[0]);
            layer.asset = Some(id);
            self.project.layers.push(layer);
            self.select(self.project.layers.len() - 1);
            self.rebuild();
        }
        self.message = "Loaded".into();
        Ok(())
    }
    fn export(&mut self, folder: &Path) -> Result<(), String> {
        let mut dst = folder.join("Postcard");
        for i in 2..=10000 {
            if !dst.exists() {
                break;
            }
            dst = folder.join(format!("Postcard-{i}"));
        }
        self.project.export(&dst, &self.assets)?;
        self.message = format!(
            "Saved {} in the selected folder",
            dst.file_name().unwrap().to_string_lossy()
        );
        Ok(())
    }
    fn click(&mut self, c: &mut Canvas, tool: Tool) {
        let mut bounds = self.project.layers[self.selected].bounds(self.time);
        if matches!(tool, Tool::Move) {
            let p = (
                (self.pointer.0 - self.board.x) / self.zoom,
                (self.pointer.1 - self.board.y) / self.zoom,
            );
            let pick = if !self.project.layers[self.selected].hidden && inside(bounds, p) {
                Some(self.selected)
            } else {
                self.project
                    .layers
                    .iter()
                    .enumerate()
                    .rev()
                    .find(|(_, l)| !l.hidden && inside(l.bounds(self.time), p))
                    .map(|(i, _)| i)
            };
            let Some(i) = pick else { return };
            self.select(i);
            bounds = self.project.layers[i].bounds(self.time);
        }
        let i = self.selected;
        let count = self.project.layers.len();
        match tool {
            Tool::Select(n) => {
                self.select(n);
                return;
            }
            Tool::Play => {
                self.start();
                return;
            }
            Tool::Preview => {
                self.preview = !self.preview;
                return;
            }
            Tool::Size => {
                self.compact = !self.compact;
                return;
            }
            Tool::Open | Tool::Import => {
                let ext = if matches!(tool, Tool::Open) {
                    &["canto"][..]
                } else {
                    &["png", "svg"][..]
                };
                if let Some(path) = FileDialog::new().add_filter("Canto files", ext).pick_file()
                    && let Err(e) = self.load(c, &path)
                {
                    self.message = e
                }
                return;
            }
            Tool::Export => {
                if let Some(folder) = FileDialog::new().pick_folder()
                    && let Err(e) = self.export(&folder)
                {
                    self.message = e
                }
                return;
            }
            Tool::Undo | Tool::Redo => {
                self.restore(matches!(tool, Tool::Undo));
                return;
            }
            Tool::Seek => (),
            _ => self.checkpoint(),
        }
        self.playing = None;
        let l = &mut self.project.layers[i];
        match tool {
            Tool::Eye(n) => self.project.layers[n].hidden = !self.project.layers[n].hidden,
            Tool::Add(_) | Tool::Duplicate if count >= 128 => {
                self.message = "128 layer limit".into();
                return;
            }
            Tool::Add(is_text) => {
                self.project.layers.push(if is_text {
                    Layer::label("Text", [80., 90., 300., 62.], 36., "New text")
                } else {
                    Layer::new("Shape", [200., 120., 128., 100.], COLORS[4])
                });
                self.select(count);
                self.scroll = 0;
            }
            Tool::Duplicate => {
                let mut next = l.clone();
                next.name.push_str(" copy");
                next.x += 12.;
                next.y += 12.;
                for point in next.keys.values_mut() {
                    point.0 += 12.;
                    point.1 += 12.
                }
                self.project.layers.push(next);
                self.select(count);
                self.scroll = 0;
            }
            Tool::Delete if count > 1 => {
                self.project.layers.remove(i);
                self.select(i.min(count - 2));
                self.scroll = self.scroll.min(count - 2)
            }
            Tool::Reorder(up) => {
                let next = if up {
                    (i + 1).min(count - 1)
                } else {
                    i.saturating_sub(1)
                };
                self.project.layers.swap(i, next);
                self.select(next);
            }
            Tool::Color(n) => l.color = COLORS[n].into(),
            Tool::Keyframe => {
                if l.keys.remove(&self.time).is_none() {
                    l.keys.insert(self.time, (bounds.x, bounds.y));
                }
            }
            Tool::Field(_) | Tool::Seek | Tool::Move | Tool::Resize => {
                let value = match tool {
                    Tool::Field(4) => {
                        if l.text.is_some() {
                            l.size
                        } else {
                            l.radius
                        }
                    }
                    Tool::Field(5) => l.opacity * 100.,
                    Tool::Field(0) => bounds.x,
                    Tool::Field(1) => bounds.y,
                    _ => 0.,
                };
                self.drag = Some(Drag {
                    tool,
                    origin: self.pointer,
                    initial: bounds,
                    value,
                });
                if matches!(tool, Tool::Seek) {
                    self.drag_to();
                }
                return;
            }
            _ => return,
        }
        self.rebuild();
    }
    fn drag_to(&mut self) {
        let Some(d) = self.drag else { return };
        let dx = self.pointer.0 - d.origin.0;
        let dy = self.pointer.1 - d.origin.1;
        let (x, y) = (dx / self.zoom, dy / self.zoom);
        let r = d.initial;
        let l = &mut self.project.layers[self.selected];
        match d.tool {
            Tool::Move => l.position(self.time, (r.x + x).round(), (r.y + y).round()),
            Tool::Resize => {
                l.w = (r.w + x).round().max(8.);
                l.h = (r.h + y).round().max(8.);
            }
            Tool::Field(0) => l.position(self.time, (d.value + dx).round(), r.y),
            Tool::Field(1) => l.position(self.time, r.x, (d.value + dx).round()),
            Tool::Field(2) => l.w = (r.w + dx).round().max(8.),
            Tool::Field(3) => l.h = (r.h + dx).round().max(8.),
            Tool::Field(4) => {
                if l.text.is_some() {
                    l.size = (d.value + dx).round().clamp(4., 240.)
                } else {
                    l.radius = (d.value + dx).round().clamp(0., 500.)
                }
            }
            Tool::Field(5) => l.opacity = ((d.value + dx) / 100.).clamp(0., 1.),
            Tool::Seek => {
                self.time = (((self.pointer.0 - self.timeline.x) / self.timeline.w).clamp(0., 1.)
                    * END as f32)
                    .round() as u16;
                return;
            }
            _ => return,
        }
        self.rebuild()
    }
}
struct App {
    studio: Studio,
    canvas: Canvas,
}
impl App {
    fn new(gpu: &Gpu) -> Self {
        Self {
            studio: Studio::new(),
            canvas: Canvas::new(gpu),
        }
    }
}
impl Scene for App {
    fn render(&mut self, gpu: &Gpu, target: &wgpu::Texture, scale: f32) {
        if let Some(start) = self.studio.playing {
            self.studio.time = ((start.elapsed().as_millis() / 10) % END as u128) as u16;
        }
        self.canvas
            .frame(gpu, target, scale, |c, r| self.studio.paint(c, r));
    }
    fn animating(&self) -> bool {
        self.studio.playing.is_some()
    }
    fn event(&mut self, w: &Window, e: WindowEvent) {
        let s = &mut self.studio;
        if s.project.layers[s.selected].text.is_some() && !s.preview {
            let version = s.editor.document.revision();
            if s.editor.event(&self.canvas, w, &e) {
                if version != s.editor.document.revision() {
                    s.checkpoint();
                    s.project.layers[s.selected].text = Some(s.editor.document.text().into());
                    s.rebuild()
                }
                w.request_redraw();
                return;
            }
        }
        match e {
            WindowEvent::CursorMoved { position, .. } => {
                let p = position.to_logical::<f32>(w.scale_factor());
                s.pointer = (p.x, p.y);
                s.drag_to();
                let hot = s.targets.iter().rev().find(|(r, _)| inside(*r, s.pointer));
                w.set_cursor(match hot.map(|x| x.1) {
                    Some(Tool::Field(_)) => winit::window::CursorIcon::EwResize,
                    Some(Tool::Move) => winit::window::CursorIcon::Grab,
                    Some(Tool::Resize) => winit::window::CursorIcon::SeResize,
                    Some(_) => winit::window::CursorIcon::Pointer,
                    _ => winit::window::CursorIcon::Default,
                });
            }
            WindowEvent::MouseInput {
                state,
                button: MouseButton::Left,
                ..
            } => {
                if state == ElementState::Released {
                    s.drag = None
                } else if let Some(&(_, tool)) =
                    s.targets.iter().rev().find(|(r, _)| inside(*r, s.pointer))
                {
                    s.click(&mut self.canvas, tool)
                }
            }
            WindowEvent::MouseWheel { delta, .. } if s.pointer.0 < 210. => {
                let up = match delta {
                    MouseScrollDelta::LineDelta(_, v) => v > 0.,
                    MouseScrollDelta::PixelDelta(p) => p.y > 0.,
                };
                if up {
                    s.scroll = s.scroll.saturating_sub(1)
                } else {
                    s.scroll = (s.scroll + 1).min(s.project.layers.len().saturating_sub(5))
                }
            }
            WindowEvent::ModifiersChanged(m) => s.mods = m.state(),
            WindowEvent::Focused(false) => s.drag = None,
            WindowEvent::DroppedFile(path) => {
                if let Err(e) = s.load(&mut self.canvas, &path) {
                    s.message = e
                }
            }
            WindowEvent::KeyboardInput { event, .. } if event.state.is_pressed() => {
                match event.logical_key.as_ref() {
                    Key::Named(NamedKey::Space) => s.start(),
                    Key::Named(NamedKey::Escape) => s.preview = false,
                    Key::Named(NamedKey::Delete | NamedKey::Backspace) => {
                        s.click(&mut self.canvas, Tool::Delete)
                    }
                    Key::Character("z" | "Z") if s.mods.super_key() || s.mods.control_key() => {
                        s.restore(!s.mods.shift_key())
                    }
                    Key::Character("p" | "P") => s.preview = !s.preview,
                    _ => return,
                }
            }
            _ => return,
        }
        if s.editor.focused() {
            s.editor.synchronize_ime(w);
        }
        w.request_redraw();
    }
}
fn main() {
    let mut args = std::env::args_os().skip(1);
    match args.next().as_deref().and_then(|s| s.to_str()) {
        Some("--snapshot") => {
            snapshot(args.next().expect("PNG path"), 1280, 824, 1., App::new).unwrap()
        }
        Some("--export") => Project::default()
            .export(Path::new(&args.next().expect("new directory")), &[])
            .unwrap(),
        _ => window::run_windows(
            vec![
                window::attributes("Canto Studio")
                    .with_inner_size(winit::dpi::LogicalSize::new(1280, 824))
                    .with_min_inner_size(winit::dpi::LogicalSize::new(1030, 740)),
            ],
            |gpu, _| App::new(gpu),
        )
        .unwrap(),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn drag_keyframe_undo_and_export() {
        let mut editor = Studio::new();
        editor.checkpoint();
        let before = editor.project.layers[0].bounds(150);
        editor.time = 150;
        editor.drag = Some(Drag {
            tool: Tool::Move,
            origin: (0., 0.),
            initial: before,
            value: 0.,
        });
        editor.pointer = (25., 8.);
        editor.drag_to();
        assert_eq!(editor.project.layers[0].bounds(150).x, before.x + 25.);
        editor.restore(true);
        assert_eq!(editor.project.layers[0].bounds(150).x, before.x);
        editor.restore(false);
        let dir = std::env::temp_dir().join(format!(
            "canto-postcard-{}-{}",
            std::process::id(),
            std::time::SystemTime::now()
                .duration_since(std::time::UNIX_EPOCH)
                .unwrap()
                .as_nanos()
        ));
        editor.project.export(&dir, &[]).unwrap();
        assert!(editor.project.export(&dir, &[]).is_err());
        for name in ["view", "Postcard"] {
            let stylesheet = if name == "view" { "style" } else { name };
            canto_canvas::compiler::compile_file(
                &dir.join(format!("{name}.ui")),
                &dir.join(format!("{stylesheet}.css")),
            )
            .unwrap();
        }
        let restored: Project =
            serde_json::from_slice(&fs::read(dir.join("scene.canto")).unwrap()).unwrap();
        assert_eq!(restored.layers[0].bounds(150).x, before.x + 25.);
        fs::remove_dir_all(dir).unwrap()
    }
}
