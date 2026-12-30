mod art;
mod controls;
use art::{Art, Form};
use canto_canvas::{
    paint::Canvas,
    snapshot,
    ui::{Action, Pointer, Ui},
    window::{self, Gpu, Scene},
};
use std::time::{Duration, Instant};
use winit::{
    event::{ElementState, MouseButton, WindowEvent},
    keyboard::{Key, NamedKey},
    window::Window,
};

const FORMS: [Form; 3] = [Form::Wave, Form::Orbit, Form::Bloom];
const IDS: [&str; 3] = ["wave", "orbit", "bloom"];
#[derive(Default)]
struct State {
    art: Art,
    paused: bool,
    once: bool,
    dragging: bool,
}
impl State {
    fn tick(&mut self, dt: f32) {
        if self.paused || self.dragging {
            return;
        }
        if self.once && self.art.time + self.art.speed * dt >= 12. {
            self.art.time = 12.;
            self.paused = true;
        } else {
            self.art.advance(dt)
        }
    }
    fn change(&mut self, action: Action) {
        match action {
            Action::Slide(id, value) => match id.as_str() {
                "speed" => self.art.speed = 0.25 + value * 1.75,
                "amplitude" => self.art.amplitude = value,
                "lines" => self.art.lines = 12 + (value * 100.).round() as usize,
                "seek" => {
                    self.art.time = value * 12.;
                    self.dragging = true;
                }
                _ => (),
            },
            Action::Click(id) => match id.as_str() {
                "play" => {
                    if self.art.time >= 12. {
                        self.art.time = 0.;
                    }
                    self.paused = !self.paused;
                }
                "reset" => *self = Self::default(),
                "loop" => self.once = !self.once,
                "shuffle" => {
                    let seed = std::time::SystemTime::now()
                        .duration_since(std::time::UNIX_EPOCH)
                        .unwrap()
                        .subsec_nanos() as usize;
                    self.art.form = FORMS[(self.art.form as usize + 1 + seed % 2) % 3];
                    self.art.palette = (self.art.palette + 1 + seed % 3) % 4;
                    self.art.amplitude = 0.25 + (seed % 65) as f32 / 100.;
                    self.art.lines = 24 + seed % 75;
                }
                "p0" | "p1" | "p2" | "p3" => self.art.palette = id[1..].parse().unwrap(),
                _ => {
                    if let Some(i) = IDS.iter().position(|&s| s == id) {
                        self.art.form = FORMS[i]
                    }
                }
            },
        }
    }
    fn sync(&self, ui: &mut Ui) {
        let a = &self.art;
        for (i, name) in IDS.iter().enumerate() {
            ui.get_mut(name).unwrap().checked = i == a.form as usize;
        }
        for i in 0..4 {
            ui.get_mut(&format!("p{i}")).unwrap().checked = i == a.palette;
        }
        ui.get_mut("palette").unwrap().text =
            ["Afterglow", "Lagoon", "Citrus", "Silver"][a.palette].into();
        ui.get_mut("rate").unwrap().text = format!("{:.2}×", a.speed);
        ui.get_mut("count").unwrap().text = a.lines.to_string();
        ui.get_mut("amp").unwrap().text = format!("{:.0}%", a.amplitude * 100.);
        ui.get_mut("speed").unwrap().value = (a.speed - 0.25) / 1.75;
        ui.get_mut("amplitude").unwrap().value = a.amplitude;
        ui.get_mut("lines").unwrap().value = (a.lines - 12) as f32 / 100.;
        ui.get_mut("time").unwrap().text = format!("00:{:02}", a.time as i32);
        ui.get_mut("seek").unwrap().value = a.time / 12.;
    }
}
struct Studio {
    live: Option<canto_canvas::live::LiveView>,
    inspector: canto_canvas::inspector::Inspector,
    dark: bool,
    canvas: Canvas,
    ui: Ui,
    state: State,
    last: Option<Instant>,
    snapshot_at: Option<Duration>,
    cursor: (f32, f32),
}
fn layout() -> Ui {
    Ui::parse(
        include_str!("studio.ui"),
        &canto_canvas::shadcn::DARK.application(include_str!("studio.css")),
    )
    .unwrap()
}
impl Studio {
    fn new(gpu: &Gpu) -> Self {
        Self {
            inspector: Default::default(),
            live: None,
            dark: true,
            canvas: Canvas::new(gpu),
            ui: layout(),
            state: State::default(),
            last: None,
            snapshot_at: None,
            cursor: (-1., -1.),
        }
    }
    fn pointer(&mut self, window: &Window, phase: Pointer) {
        let release = phase == Pointer::Up;
        if let Some(action) = self.ui.pointer(self.cursor.0, self.cursor.1, phase) {
            self.state.change(action);
            self.last = None;
        }
        if release {
            self.state.dragging = false;
        }
        window.set_cursor(self.ui.cursor_at(self.cursor.0, self.cursor.1));
        window.request_redraw();
    }
}
impl Scene for Studio {
    #[cfg(feature = "desktop")]
    fn accessible_ui(&self) -> Option<&Ui> {
        Some(&self.ui)
    }
    #[cfg(feature = "desktop")]
    fn accessibility_action(&mut self, request: accesskit::ActionRequest) {
        if let Some(action) = self.ui.accessibility_action(request) {
            self.state.change(action);
            self.state.dragging = false;
            self.last = None
        }
    }

    fn render(&mut self, gpu: &Gpu, target: &wgpu::Texture, scale: f32) {
        let now = Instant::now();
        if let Some(last) = self.last.replace(now) {
            self.state.tick((now - last).as_secs_f32());
        }
        self.state.sync(&mut self.ui);
        self.ui.set_dark(self.dark);
        let s = &self.state;
        self.canvas.frame(gpu, target, scale, |c, r| {
            let start = Instant::now();
            self.ui.layout(r.w, r.h);
            let draw = |c: &mut Canvas, el: &canto_canvas::ui::Element| {
                controls::draw(c, el, &s.art, !s.paused, !s.once, self.dark)
            };
            if let Some(t) = self.snapshot_at {
                self.ui.draw_at(c, t, draw)
            } else {
                self.ui.draw(c, draw)
            }
            self.inspector
                .draw(c, r, &self.ui, self.cursor, start.elapsed());
        });
    }
    fn wake(&mut self, window: &Window) -> Option<Instant> {
        let live = self.live.as_mut()?;
        let size = window.inner_size().to_logical::<f32>(window.scale_factor());
        match live.poll(Instant::now(), &mut self.ui, |ui| {
            for name in [
                "wave",
                "orbit",
                "bloom",
                "p0",
                "p1",
                "p2",
                "p3",
                "palette",
                "rate",
                "count",
                "amp",
                "speed",
                "amplitude",
                "lines",
                "time",
                "seek",
            ] {
                if ui.get_mut(name).is_none() {
                    return Err(format!("missing Studio binding #{name}"));
                }
            }
            ui.set_dark(self.dark);
            self.state.sync(ui);
            ui.try_layout(size.width, size.height)
        }) {
            Ok(true) => {
                self.state.dragging = false;
                window.set_title("Canto Canvas · Motion Studio · Live CSS");
                window.request_redraw();
            }
            Ok(false) => (),
            Err(e) => {
                eprintln!("reload: {e}");
                window.set_title("Canto Canvas · CSS or view error — see terminal");
            }
        }
        Some(live.deadline())
    }
    fn animating(&self) -> bool {
        self.ui.animating() || (!self.state.paused && !self.state.dragging)
    }
    fn event(&mut self, window: &Window, event: WindowEvent) {
        match &event {
            WindowEvent::MouseInput { .. } => self.inspector.event("button"),
            WindowEvent::MouseWheel { .. } => self.inspector.event("wheel"),
            WindowEvent::KeyboardInput { .. } => self.inspector.event("keyboard"),
            _ => (),
        }
        match event {
            WindowEvent::CursorMoved { position, .. } => {
                let p = position.to_logical::<f32>(window.scale_factor());
                self.cursor = (p.x, p.y);
                self.pointer(window, Pointer::Move);
            }
            WindowEvent::MouseWheel { delta, .. } => {
                use winit::event::MouseScrollDelta;
                let (x, y) = match delta {
                    MouseScrollDelta::PixelDelta(d) => {
                        let d = d.to_logical::<f32>(window.scale_factor());
                        (d.x, d.y)
                    }
                    MouseScrollDelta::LineDelta(x, y) => (x * 36., y * 36.),
                };
                if self.ui.scroll(self.cursor.0, self.cursor.1, -x, -y) {
                    window.request_redraw()
                }
            }
            WindowEvent::MouseInput {
                button: MouseButton::Left,
                state,
                ..
            } => {
                self.pointer(
                    window,
                    if state.is_pressed() {
                        Pointer::Down
                    } else {
                        Pointer::Up
                    },
                );
            }
            WindowEvent::CursorLeft { .. } | WindowEvent::Focused(false) => {
                self.ui.cancel();
                self.state.dragging = false;
                self.cursor = (-1., -1.);
                window.request_redraw();
            }
            WindowEvent::KeyboardInput { event, .. }
                if event.state == ElementState::Pressed && !event.repeat =>
            {
                match event.logical_key.as_ref() {
                    Key::Named(NamedKey::Space) => {
                        self.state.change(Action::Click("play".into()));
                        self.last = None;
                    }
                    Key::Named(NamedKey::F2) => self.inspector.toggle_performance(),
                    Key::Named(NamedKey::F3) => println!("{}", self.inspector.trace()),
                    Key::Named(NamedKey::F1) | Key::Character("i" | "I") => self.inspector.toggle(),
                    Key::Character("t" | "T") => self.dark = !self.dark,
                    Key::Character("r" | "R") => self.ui.restart_animations(),
                    _ => return,
                }
                window.request_redraw();
            }
            _ => (),
        }
    }
}
fn main() {
    let mut args = std::env::args_os().skip(1);
    let mode = args.next();
    if mode.as_deref() == Some(std::ffi::OsStr::new("--snapshot")) {
        let path = args.next().expect("expected a PNG path");
        let form = match args.next().as_deref().and_then(|x| x.to_str()) {
            Some("orbit") => Form::Orbit,
            Some("bloom") => Form::Bloom,
            _ => Form::Wave,
        };
        let time = args.next().map(|arg| {
            Duration::from_millis(
                arg.to_string_lossy()
                    .parse()
                    .expect("expected milliseconds"),
            )
        });
        let mode = args.next();
        snapshot(path, 1160, 740, 1., |gpu| {
            let mut app = Studio::new(gpu);
            app.state.art.form = form;
            match mode.as_deref().and_then(|x| x.to_str()) {
                Some("inspect") => {
                    app.inspector.toggle();
                    app.cursor = (910., 245.);
                }
                Some("light") => app.dark = false,
                _ => (),
            }
            app.snapshot_at = Some(time.unwrap_or(Duration::from_secs(2)));
            if let Some(time) = time {
                app.state.tick(time.as_secs_f32());
            }
            app
        })
        .unwrap()
    } else {
        window::run("Canto Canvas · Motion Studio", |gpu| {
            let mut studio = Studio::new(gpu);
            if mode.as_deref() == Some(std::ffi::OsStr::new("--live")) {
                let root = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("demo");
                studio.live = Some(
                    canto_canvas::live::LiveView::new(
                        root.join("studio.ui"),
                        root.join("studio.css"),
                    )
                    .with_base_css(canto_canvas::shadcn::DARK.application("")),
                );
            }
            studio
        })
        .unwrap()
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn controls_fit_and_change_the_scene() {
        let mut ui = layout();
        let mut state = State::default();
        state.sync(&mut ui);
        for (w, h) in [(880., 660.), (1160., 740.), (1800., 900.)] {
            ui.layout(w, h);
            for el in ui.elements() {
                let r = el.bounds;
                assert!(
                    r.x >= 0.
                        && r.y >= 0.
                        && r.w > 0.
                        && r.h > 0.
                        && r.x + r.w <= w
                        && r.y + r.h <= h,
                    "{}: {:?}",
                    el.id,
                    r
                );
            }
            for id in ["orbit", "p1", "reset"] {
                let (x, y) = ui.get_mut(id).unwrap().bounds.center();
                ui.pointer(x, y, Pointer::Down);
                state.change(ui.pointer(x, y, Pointer::Up).unwrap());
                state.sync(&mut ui);
                match id {
                    "orbit" => assert!(state.art.form == Form::Orbit),
                    "p1" => assert_eq!(state.art.palette, 1),
                    _ => assert!(state.art.form == Form::Wave && state.art.palette == 0),
                }
            }
        }
    }
    #[test]
    fn transport_wraps_stops_and_restarts() {
        let mut s = State::default();
        s.tick(10.);
        assert!((s.art.time - 0.4).abs() < 0.001);
        s.change(Action::Click("loop".into()));
        s.tick(12.);
        assert!(s.paused && s.art.time == 12.);
        s.change(Action::Click("play".into()));
        assert!(!s.paused && s.art.time == 0.);
        s.change(Action::Slide("seek".into(), 0.25));
        s.tick(1.);
        assert_eq!(s.art.time, 3.);
    }
}
