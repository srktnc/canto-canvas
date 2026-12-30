//! An editable isometric world using Canvas geometry and immediate controls.
mod world;
use canto_canvas::{
    paint::*,
    snapshot,
    widgets::{Dock, DockLayout, Panel, Placement, Widgets},
    window::{self, Gpu, Scene},
};
use std::time::Instant;
use winit::{
    event::{MouseButton, MouseScrollDelta, WindowEvent},
    keyboard::{Key, NamedKey},
    window::Window,
};
use world::{Camera, Entity, KINDS, PALETTE};

#[derive(Clone, PartialEq)]
struct Level {
    entities: Vec<Entity>,
    selected: usize,
}
impl Default for Level {
    fn default() -> Self {
        let entries = [
            (0, 0, 0, 0.75),
            (1, -3, -2, 0.5),
            (1, -2, -3, 0.26),
            (1, -3, 2, 0.6),
            (1, 1, -3, 0.36),
            (1, 3, -3, 0.5),
            (1, 4, 2, 0.4),
            (1, -1, 3, 0.32),
            (2, 3, 1, 0.35),
            (2, 1, 3, 0.48),
            (2, -3, -1, 0.16),
            (3, 0, 2, 0.25),
            (3, -1, 1, 0.36),
        ];
        let entities = entries
            .into_iter()
            .map(|(kind, x, y, scale)| Entity {
                scale,
                ..Entity::new(kind, x, y)
            })
            .collect();
        Self {
            entities,
            selected: 0,
        }
    }
}
impl Level {
    fn move_by(&mut self, dx: i32, dy: i32) {
        if let Some(e) = self.entities.get_mut(self.selected) {
            e.x = (e.x + dx).clamp(-4, 4);
            e.y = (e.y + dy).clamp(-4, 4)
        }
    }
    fn delete(&mut self) {
        if self.entities.len() > 1 {
            self.entities.remove(self.selected);
            self.selected = self.selected.min(self.entities.len() - 1);
        }
    }
    fn duplicate(&mut self) {
        let mut entity = self.entities[self.selected].clone();
        entity.x = if entity.x == 4 { -4 } else { entity.x + 1 };
        self.entities.push(entity);
        self.selected = self.entities.len() - 1;
    }
    fn pick(&self, cam: Camera, pos: (f32, f32)) -> Option<usize> {
        self.entities
            .iter()
            .enumerate()
            .filter(|(_, o)| o.pick(cam, pos))
            .max_by_key(|(_, o)| o.depth())
            .map(|(i, _)| i)
    }
}
#[derive(Clone, Copy)]
enum Drag {
    Pan {
        origin: (f32, f32),
        initial: (f32, f32),
    },
    Move {
        origin: (f32, f32),
        initial: (i32, i32),
    },
}

struct Model {
    scene: Level,
    history: Vec<Level>,
    redo: Vec<Level>,
    before: Option<Level>,
    canvas: Rect,
    list: Rect,
    first: usize,
    zoom: f32,
    pan: (f32, f32),
    drag: Option<Drag>,
    notice: String,
    grid: bool,
    play: bool,
    time: f32,
    reveal: bool,
    changed: bool,
}
impl Default for Model {
    fn default() -> Self {
        Self {
            scene: Level::default(),
            history: vec![],
            redo: vec![],
            before: None,
            canvas: Rect::default(),
            list: Rect::default(),
            first: 0,
            zoom: 1.,
            pan: (0., 0.),
            drag: None,
            notice: String::new(),
            grid: true,

            play: false,
            time: 0.24,
            reveal: false,
            changed: false,
        }
    }
}
fn inside(r: Rect, (x, y): (f32, f32)) -> bool {
    x >= r.x && y >= r.y && x < r.x + r.w && y < r.y + r.h
}
fn small(p: &mut Panel<'_>, r: Rect, label: &str) {
    p.text(r, label, p.theme.muted, 12., Align::Left);
}
fn heading(p: &mut Panel<'_>, r: Rect, label: &str) {
    p.canvas.vg.save();
    p.canvas.vg.intersect_scissor(r.x, r.y, r.w, r.h);
    p.canvas.text(
        r,
        label,
        p.canvas.font(p.theme.ink, 23., 400., true),
        Align::Left,
    );
    p.canvas.vg.restore();
}
impl Model {
    fn begin(&mut self) {
        self.before = Some(self.scene.clone())
    }
    fn record(&mut self, old: Level) {
        if old.entities != self.scene.entities {
            self.history.push(old);
            if self.history.len() > 128 {
                self.history.remove(0);
            }
            self.redo.clear();
            self.changed = true;
        }
    }
    fn end(&mut self) {
        if let Some(old) = self.before.take() {
            self.record(old)
        }
        self.drag = None;
    }
    fn undo(&mut self) {
        if let Some(old) = self.history.pop() {
            self.redo.push(std::mem::replace(&mut self.scene, old));
            self.reveal = true;
            self.changed = true
        }
    }
    fn redo(&mut self) {
        if let Some(next) = self.redo.pop() {
            self.history.push(std::mem::replace(&mut self.scene, next));
            self.reveal = true;
            self.changed = true
        }
    }
    fn frame(&mut self) {
        self.zoom = 1.;
        self.pan = (0., 0.);
    }
    fn camera(&self) -> Camera {
        Camera::new(self.canvas, self.zoom, self.pan)
    }
    fn select(&mut self, index: usize) {
        self.scene.selected = index;
        self.reveal = true;
        self.changed = true
    }
    fn down(&mut self, pos: (f32, f32), pan_only: bool) {
        if !inside(self.canvas, pos) {
            return;
        }
        self.begin();
        let cam = self.camera();
        self.drag = if let Some(i) = self.scene.pick(cam, pos)
            && !pan_only
        {
            self.select(i);
            let e = &self.scene.entities[i];
            Some(Drag::Move {
                origin: cam.unproject(pos.0, pos.1, 0.),
                initial: (e.x, e.y),
            })
        } else {
            Some(Drag::Pan {
                origin: pos,
                initial: self.pan,
            })
        };
    }
    fn drag(&mut self, pos: (f32, f32)) {
        match self.drag {
            Some(Drag::Pan { origin, initial }) => {
                self.pan = (initial.0 + pos.0 - origin.0, initial.1 + pos.1 - origin.1)
            }
            Some(Drag::Move { origin, initial }) => {
                let end = self.camera().unproject(pos.0, pos.1, 0.);
                let e = &mut self.scene.entities[self.scene.selected];
                e.x = (initial.0 + (end.0 - origin.0).round() as i32).clamp(-4, 4);
                e.y = (initial.1 + (end.1 - origin.1).round() as i32).clamp(-4, 4);
            }
            _ => (),
        }
    }
    fn wheel(&mut self, pos: (f32, f32), lines: f32) {
        if inside(self.canvas, pos) {
            let point = self.camera().unproject(pos.0, pos.1, 0.);
            self.zoom = (self.zoom * (lines * 0.08).exp()).clamp(0.4, 3.0);
            let next = self.camera().project(point.0, point.1, 0.);
            self.pan.0 += pos.0 - next.0;
            self.pan.1 += pos.1 - next.1;
        } else if inside(self.list, pos) {
            self.first = self
                .first
                .saturating_add_signed((-lines.signum() * lines.abs().ceil()) as isize);
        }
    }
    fn hierarchy(&mut self, p: &mut Panel<'_>, r: Rect) {
        p.fill(r, 12., p.theme.panel);
        let view = r.inset(14.);
        let x = view.x;
        let y = view.y;
        let h = Rect::new(x, y, view.w, 28.);
        small(p, h, "HIERARCHY");
        p.text(
            h,
            &self.scene.entities.len().to_string(),
            p.theme.accent,
            13.,
            Align::Right,
        );
        self.list = Rect::new(x, y + 40., view.w, view.h - 88.);
        let count = (self.list.h / 34.).floor() as usize;
        if self.reveal {
            self.first = self
                .first
                .min(self.scene.selected)
                .max((self.scene.selected + 1).saturating_sub(count));
            self.reveal = false;
        }
        self.first = self
            .first
            .min(self.scene.entities.len().saturating_sub(count));
        for (row, i) in (self.first..self.scene.entities.len())
            .take(count)
            .enumerate()
        {
            let e = &self.scene.entities[i];
            let rect = Rect::new(x, self.list.y + row as f32 * 34., view.w, 31.);
            let name = format!("{}  {:02}", KINDS[e.kind], i + 1);
            let color = if e.visible {
                Color::hex(PALETTE[e.tint])
            } else {
                p.theme.muted
            };
            if p.tree_row(
                200 + i as u64,
                rect,
                0,
                &name,
                None,
                self.scene.selected == i,
            ) {
                self.select(i)
            }
            p.canvas.dot(x + 14., rect.center().1, 4., color);
        }
        small(
            p,
            Rect::new(x, y + view.h - 34., view.w, 34.),
            "Shift-drag tabs to float",
        );
    }
    fn inspector(&mut self, p: &mut Panel<'_>, r: Rect) {
        p.fill(r, 12., p.theme.panel);
        let view = r.inset(18.);
        let row = |n: f32, h: f32| Rect::new(view.x, view.y + n, view.w, h);
        small(p, row(0., 24.), "INSPECTOR");
        let e = &mut self.scene.entities[self.scene.selected];
        heading(p, row(32., 34.), KINDS[e.kind]);
        p.switch(
            30,
            Rect::new(view.x + view.w - 40., view.y + 36., 40., 22.),
            &mut e.visible,
        );
        p.divider(row(79., 1.));
        small(p, row(92., 24.), "POSITION");
        for (i, (axis, channel)) in [("X", &mut e.x), ("Y", &mut e.y), ("Z", &mut e.z)]
            .into_iter()
            .enumerate()
        {
            let rect = row(125. + i as f32 * 42., 32.);
            p.label(rect, axis);
            p.number(
                31 + i as u64,
                Rect {
                    x: rect.x + 30.,
                    w: rect.w - 30.,
                    ..rect
                },
                channel,
                if i == 2 { 0..=8 } else { -4..=4 },
            );
        }
        p.label(row(264., 25.), "Scale");
        p.text(
            row(264., 25.),
            &format!("{:.2}×", e.factor()),
            p.theme.accent,
            13.,
            Align::Right,
        );
        p.slider(35, row(292., 24.), &mut e.scale);
        p.divider(row(330., 1.));
        small(p, row(342., 24.), "MATERIAL");
        p.swatches(36, row(374., 35.), &PALETTE.map(Color::hex), &mut e.tint);
        if p.button(37, row(view.h - 83., 36.), "Duplicate") {
            self.scene.duplicate();
            self.reveal = true;
        }
        if self.scene.entities.len() > 1 && p.button(38, row(view.h - 38., 36.), "Delete") {
            self.scene.delete();
            self.reveal = true;
        }
    }
    fn draw(&mut self, p: &mut Panel<'_>, layout: &mut DockLayout) {
        let r = p.area;
        p.fill(r, 0., Color::hex(canto_canvas::shadcn::DARK.background));
        let bar = Rect::new(20., 12., r.w - 40., 36.);
        heading(p, bar, "Canto Forge");
        let action = |i: f32| Rect::new(174. + i * 90., 12., 84., 36.);
        if p.button(6, action(0.), "Save UI") {
            self.notice = match std::fs::write(LAYOUT, layout.to_json()) {
                Ok(()) => "Saved forge-layout.json".into(),
                Err(e) => format!("Save failed · {e}"),
            };
        }
        if p.button(7, action(1.), "Load UI") {
            self.notice = match std::fs::read_to_string(LAYOUT)
                .map_err(|e| e.to_string())
                .and_then(|s| DockLayout::from_json(&s, TABS.len()))
            {
                Ok(saved) => {
                    *layout = saved;
                    "Loaded forge-layout.json".into()
                }
                Err(e) => format!("Load failed · {e}"),
            };
        }
        if p.button(8, action(2.), "Reset UI") {
            *layout = initial_layout();
            self.notice.clear();
        }
        let right = |x, w| Rect::new(r.w - x - 20., 12., w, 36.);
        p.checkbox(1, right(402., 74.), "Grid", &mut self.grid);
        if p.button(2, right(323., 65.), "Undo") {
            self.undo()
        }
        if p.button(3, right(250., 65.), "Redo") {
            self.redo()
        }
        if p.button(4, right(177., 77.), "Frame") {
            self.frame()
        }
        if p.primary(5, right(92., 92.), if self.play { "Pause" } else { "Play" }) {
            self.play = !self.play;
            self.changed = true;
        }
        let before = self.scene.clone();
        let body = Rect::new(14., 64., r.w - 28., r.h - 110.);
        self.list = Rect::default();
        self.canvas = Rect::default();
        p.dock_area(9, body, layout, &TABS, |p, tab, rect| {
            p.fill(rect, 8., p.theme.panel);
            match tab {
                0 if rect.w >= 160. && rect.h >= 90. => self.viewport(p, rect),
                1 if rect.w >= 150. && rect.h >= 155. => self.hierarchy(p, rect),
                2 if rect.w >= 205. && rect.h >= 530. => self.inspector(p, rect),
                3 if rect.w >= 180. && rect.h >= 78. => self.assets(p, rect),
                _ => p.text(rect, "Resize panel", p.theme.muted, 12., Align::Center),
            }
        });
        let foot = Rect::new(23., r.h - 39., r.w - 46., 30.);
        small(
            p,
            foot,
            if self.notice.is_empty() {
                "Drag tabs to dock   ·   Shift-drag to float   ·   Scroll to zoom   ·   F to frame"
            } else {
                &self.notice
            },
        );
        p.text(
            foot,
            if self.play {
                "Simulation on"
            } else {
                "Edit mode"
            },
            p.theme.accent,
            12.,
            Align::Right,
        );
        if self.before.is_none() {
            self.record(before)
        }
    }
    fn assets(&mut self, p: &mut Panel<'_>, rect: Rect) {
        let shelf = Rect::new(rect.x + 12., rect.center().1 - 36., rect.w - 24., 72.);
        small(p, Rect { h: 22., ..shelf }, "ASSETS    /    CLICK TO ADD");
        let cell = (shelf.w + 6.) / 4.;
        for (i, name) in KINDS.iter().enumerate() {
            let label = if cell < 110. {
                ["Tower", "Fir", "Gem", "Box"][i]
            } else {
                name
            };
            if p.button(
                50 + i as u64,
                Rect::new(shelf.x + cell * i as f32, shelf.y + 31., cell - 6., 39.),
                label,
            ) {
                let xy = (-4..=4)
                    .flat_map(|y| (-4..=4).map(move |x| (x, y)))
                    .find(|&(x, y)| !self.scene.entities.iter().any(|e| e.x == x && e.y == y))
                    .unwrap_or((0, 0));
                self.scene.entities.push(Entity::new(i, xy.0, xy.1));
                self.select(self.scene.entities.len() - 1)
            }
        }
    }
    fn viewport(&mut self, p: &mut Panel<'_>, rect: Rect) {
        self.canvas = rect;
        world::viewport(
            p.canvas,
            self.canvas,
            self.camera(),
            &self.scene.entities,
            self.scene.selected,
            self.grid,
            self.time,
        );
        let v = self.canvas;
        p.badge(
            Rect::new(v.x + 14., v.y + 14., 102., 28.),
            "Isometric",
            Color::hex("bbbcff"),
        );
        p.text(
            Rect::new(v.x + v.w - 90., v.y + 14., 72., 28.),
            &format!("{:.0}%", 100. * self.zoom),
            p.theme.muted,
            13.,
            Align::Right,
        );
    }
}
const LAYOUT: &str = "forge-layout.json";
const TABS: [&str; 4] = ["Island stage", "Scene", "Properties", "Library"];
fn initial_layout() -> DockLayout {
    let mut layout = DockLayout::new(TABS.len());
    layout.place(1, 0, Placement::Split(Dock::Left, 0.184));
    layout.place(2, 0, Placement::Split(Dock::Right, 0.278));
    layout.place(3, 0, Placement::Split(Dock::Bottom, 0.19));
    layout
}
struct Workbench {
    layout: DockLayout,
    canvas: Canvas,
    widgets: Widgets,
    app: Model,
    last: Instant,
    redraw: bool,
}
impl Workbench {
    fn new(gpu: &Gpu) -> Self {
        Self {
            canvas: Canvas::new(gpu),
            widgets: canto_canvas::design::themed_widgets(canto_canvas::shadcn::DARK),
            app: Model::default(),
            layout: initial_layout(),
            last: Instant::now(),
            redraw: false,
        }
    }
}
impl Scene for Workbench {
    fn render(&mut self, gpu: &Gpu, target: &wgpu::Texture, scale: f32) {
        let now = Instant::now();
        if self.app.play {
            self.app.time += (now - self.last).as_secs_f32().min(0.1);
        }
        self.last = now;
        self.app.changed = false;
        self.redraw = self.widgets.has_pending_input();
        self.canvas.frame(gpu, target, scale, |c, r| {
            self.widgets
                .draw(c, r, |p| self.app.draw(p, &mut self.layout))
        });
    }
    fn animating(&self) -> bool {
        self.app.play || self.app.changed || self.redraw
    }
    fn event(&mut self, w: &Window, e: WindowEvent) {
        let m = &mut self.app;
        match &e {
            WindowEvent::MouseInput { state, button, .. }
                if matches!(button, MouseButton::Left | MouseButton::Middle) =>
            {
                if state.is_pressed() && self.widgets.over_dock(9, 0) {
                    m.down(self.widgets.cursor(), *button == MouseButton::Middle)
                } else {
                    m.end()
                }
            }
            WindowEvent::CursorMoved { position, .. } => {
                let pos = position.to_logical::<f32>(w.scale_factor());
                m.drag((pos.x, pos.y))
            }
            WindowEvent::CursorLeft { .. } | WindowEvent::Focused(false) => m.end(),
            WindowEvent::MouseWheel { delta, .. } => {
                let n = match delta {
                    MouseScrollDelta::LineDelta(_, v) => *v,
                    MouseScrollDelta::PixelDelta(d) => {
                        d.to_logical::<f32>(w.scale_factor()).y / 32.
                    }
                };
                if self.widgets.over_dock(9, 0) || self.widgets.over_dock(9, 1) {
                    m.wheel(self.widgets.cursor(), n);
                }
                w.request_redraw();
            }
            WindowEvent::KeyboardInput { event, .. }
                if event.state.is_pressed() && m.drag.is_none() =>
            {
                let old = m.scene.clone();
                match event.logical_key.as_ref() {
                    Key::Character("f" | "F") => m.frame(),
                    Key::Character("w" | "W") => m.scene.move_by(0, -1),
                    Key::Character("a" | "A") => m.scene.move_by(-1, 0),
                    Key::Character("s" | "S") => m.scene.move_by(0, 1),
                    Key::Character("d" | "D") => m.scene.move_by(1, 0),
                    Key::Named(NamedKey::Delete | NamedKey::Backspace) => m.scene.delete(),
                    _ => {
                        self.widgets.event(w, &e);
                        return;
                    }
                }
                m.record(old);
                w.request_redraw();
                return;
            }
            _ => (),
        }
        self.widgets.event(w, &e);
    }
}
fn bench() {
    let (gpu, adapter) = Gpu::new(&wgpu::Instance::default(), None);
    let mut workbench = Workbench::new(&gpu);
    let target = gpu.device.create_texture(&wgpu::TextureDescriptor {
        label: Some("workbench bench"),
        size: wgpu::Extent3d {
            width: 1280,
            height: 800,
            depth_or_array_layers: 1,
        },
        mip_level_count: 1,
        sample_count: 1,
        dimension: wgpu::TextureDimension::D2,
        format: wgpu::TextureFormat::Rgba8Unorm,
        usage: wgpu::TextureUsages::RENDER_ATTACHMENT,
        view_formats: &[],
        texture_binding_view_dimension: None,
    });
    let mut times = vec![];
    for frame in 0..140 {
        let now = Instant::now();
        workbench.app.time = frame as f32 / 60.;
        workbench.render(&gpu, &target, 1.);
        gpu.device
            .poll(wgpu::PollType::wait_indefinitely())
            .unwrap();
        if frame >= 20 {
            times.push(now.elapsed().as_secs_f64() * 1000.)
        }
    }
    times.sort_by(f64::total_cmp);
    let info = adapter.get_info();
    println!(
        "{} / {:?}, 1280x800, 20 warmups, 120 samples, GPU wait, p50 {:.3} ms p95 {:.3} ms",
        info.name, info.backend, times[59], times[113]
    );
}
fn main() {
    match std::env::args().nth(1).as_deref() {
        Some("--bench") => bench(),
        Some(path) => snapshot(path, 1160, 740, 1., Workbench::new).unwrap(),
        None => window::run("Canto Forge", Workbench::new).unwrap(),
    }
}
#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn gesture_is_one_undo_and_zoom_holds_anchor() {
        let mut m = Model {
            canvas: Rect::new(50., 100., 600., 400.),
            ..Default::default()
        };
        let point = m.camera().project(0., 0., 1.);
        m.down(point, false);
        let to = m.camera().project(-2., -1., 1.);
        m.drag(to);
        m.end();
        let selected = &m.scene.entities[m.scene.selected];
        assert_eq!((selected.x, selected.y), (-2, -1));
        assert_eq!(m.history.len(), 1);
        m.undo();
        assert_eq!(m.scene.entities[0].x, 0);
        m.redo();
        assert_eq!(m.scene.entities[0].x, -2);
        let old = m.camera().unproject(to.0, to.1, 0.);
        m.wheel(to, 2.);
        let after = m.camera().unproject(to.0, to.1, 0.);
        assert!((old.0 - after.0).abs() < 0.001 && (old.1 - after.1).abs() < 0.001);
    }
}
