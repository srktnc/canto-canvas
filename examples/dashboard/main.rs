//! An interactive sample store. Use --snapshot PATH [light|dark|glass|minimal]
//! or pass just a PNG path for the default glass view.
mod charts;
mod data;
use canto_canvas::{
    design::{MeshGradient, Rule, Theme, validate},
    paint::{Canvas, Color},
    snapshot,
    ui::{Action, Pointer, Ui},
    window::{self, Gpu, Scene},
};
use data::*;
use winit::{
    event::{ElementState, MouseButton, WindowEvent},
    keyboard::{Key, NamedKey},
    window::Window,
};
const METRIC: [&str; 3] = ["revenue", "orders", "average"];
const PERIOD: [&str; 3] = ["week", "month", "quarter"];
const CHANNEL: [&str; 4] = ["web", "social", "stores", "partners"];
struct View {
    data: Data,
    theme: Theme,
    period: usize,
    metric: usize,
    channel: Option<usize>,
    hover: Option<usize>,
    pin: Option<usize>,
    goal: Option<f32>,
    editing: bool,
    draft: String,
    error: Option<String>,
}
impl View {
    fn new(theme: Theme) -> Self {
        Self {
            data: Data::sample(),
            theme,
            period: 1,
            metric: 0,
            channel: None,
            hover: None,
            pin: None,
            goal: None,
            editing: false,
            draft: String::new(),
            error: None,
        }
    }
    fn days(&self) -> usize {
        PERIODS[self.period]
    }
    fn set(&mut self, id: &str) {
        if let Some(i) = METRIC.iter().position(|x| *x == id) {
            self.metric = i;
        }
        if let Some(i) = PERIOD.iter().position(|x| *x == id) {
            self.period = i;
            self.pin = None;
            self.hover = None;
        }
        if let Some(i) = CHANNEL.iter().position(|x| *x == id) {
            self.channel = (self.channel != Some(i)).then_some(i);
        }
        match id {
            "theme" => {
                self.theme =
                    Theme::ALL[(Theme::ALL.iter().position(|t| *t == self.theme).unwrap() + 1) % 4]
            }
            "chart" => self.pin = if self.pin.is_some() { None } else { self.hover },
            "goal" => {
                self.draft = self.goal.map_or_else(String::new, |n| n.to_string());
                self.editing = true;
                self.error = None
            }
            _ => (),
        }
    }
    fn key(&mut self, key: Key<&str>) {
        self.error = None;
        match key {
            Key::Named(NamedKey::Escape) => self.editing = false,
            Key::Named(NamedKey::Delete) => {
                self.goal = None;
                self.editing = false
            }
            Key::Named(NamedKey::Backspace) => {
                self.draft.pop();
            }
            Key::Named(NamedKey::Enter) => {
                match validate(
                    &self.draft,
                    &[
                        Rule::Required,
                        Rule::Range {
                            min: 1.,
                            max: 100_000.,
                        },
                    ],
                ) {
                    Ok(()) => {
                        self.goal = Some(self.draft.parse().unwrap());
                        self.editing = false;
                        self.metric = 0;
                        self.channel = None;
                    }
                    Err(e) => self.error = Some(e),
                }
            }
            Key::Character(s) if s.chars().all(|c| c.is_ascii_digit()) && self.draft.len() < 7 => {
                self.draft.push_str(s)
            }
            _ => (),
        }
    }
    fn sync(&self, ui: &mut Ui) {
        for (ids, selection) in [
            (&METRIC[..], Some(self.metric)),
            (&PERIOD[..], Some(self.period)),
            (&CHANNEL[..], self.channel),
        ] {
            for (i, id) in ids.iter().enumerate() {
                ui.get_mut(id).unwrap().checked = Some(i) == selection
            }
        }
    }
    fn pick(&mut self, ui: &Ui, x: f32, y: f32) {
        let r = charts::plot(ui.get("line-plot").unwrap().bounds);
        self.hover = (x >= r.x && x <= r.x + r.w && y >= r.y && y <= r.y + r.h)
            .then(|| ((x - r.x) / r.w * (self.days() - 1) as f32).round() as usize);
    }
}
fn layout(theme: Theme) -> Ui {
    let mut css = String::from(include_str!("dashboard.css"));
    if theme == Theme::Glass {
        css.push_str("Window {background-image:url('mesh');background-size:cover}")
    }
    let tokens = if theme.is_dark() {
        canto_canvas::shadcn::DARK
    } else {
        canto_canvas::shadcn::LIGHT
    };
    theme
        .parse(include_str!("dashboard.ui"), &tokens.application(&css))
        .unwrap()
}
struct Dashboard {
    canvas: Canvas,
    ui: Ui,
    view: View,
    cursor: (f32, f32),
}
impl Dashboard {
    fn new(gpu: &Gpu, theme: Theme) -> Self {
        let mut canvas = Canvas::new(gpu);
        let mesh = MeshGradient::new(
            gpu,
            &mut canvas,
            "mesh",
            [1280, 800],
            ["1c4150", "202037", "362442", "0c1720", "162635"].map(Color::hex),
        )
        .unwrap();
        mesh.render(gpu, 0.8, [0.48, 0.5]).unwrap();
        let mut ui = layout(theme);
        let view = View::new(theme);
        view.sync(&mut ui);
        Self {
            canvas,
            ui,
            view,
            cursor: (-1., -1.),
        }
    }
    fn activate(&mut self, id: &str) {
        let previous = self.view.theme;
        self.view.set(id);
        if previous != self.view.theme {
            self.ui = layout(self.view.theme);
        }
        self.view.sync(&mut self.ui);
    }
}
impl Scene for Dashboard {
    fn render(&mut self, gpu: &Gpu, target: &wgpu::Texture, scale: f32) {
        self.canvas.frame(gpu, target, scale, |c, r| {
            self.ui.layout(r.w, r.h);
            self.ui
                .draw(c, |c, el| charts::paint(c, el.bounds, &el.id, &self.view));
            if self.view.editing {
                charts::dialog(c, r, &self.view)
            }
        })
    }
    fn animating(&self) -> bool {
        self.ui.animating()
    }
    fn event(&mut self, window: &Window, event: WindowEvent) {
        match event {
            WindowEvent::CursorMoved { position, .. } if !self.view.editing => {
                let p = position.to_logical::<f32>(window.scale_factor());
                self.cursor = (p.x, p.y);
                self.view.pick(&self.ui, p.x, p.y);
                self.ui.pointer(p.x, p.y, Pointer::Move);
                window.set_cursor(self.ui.cursor_at(p.x, p.y));
            }
            WindowEvent::MouseInput {
                state,
                button: MouseButton::Left,
                ..
            } if !self.view.editing => {
                let phase = if state == ElementState::Pressed {
                    Pointer::Down
                } else {
                    Pointer::Up
                };
                if let Some(Action::Click(id)) =
                    self.ui.pointer(self.cursor.0, self.cursor.1, phase)
                {
                    self.activate(&id)
                }
            }
            WindowEvent::KeyboardInput { event, .. } if event.state.is_pressed() => {
                if self.view.editing {
                    self.view.key(event.logical_key.as_ref());
                    self.view.sync(&mut self.ui)
                } else if !event.repeat {
                    match event.logical_key.as_ref() {
                        Key::Character("t" | "T") => self.activate("theme"),
                        Key::Character("g" | "G") => self.activate("goal"),
                        Key::Named(NamedKey::Escape) => {
                            self.view.pin = None;
                            self.view.channel = None;
                            self.view.sync(&mut self.ui)
                        }
                        _ => return,
                    }
                }
            }
            WindowEvent::CursorLeft { .. } | WindowEvent::Focused(false) => {
                self.view.hover = None;
                self.ui.cancel()
            }
            _ => return,
        }
        window.request_redraw()
    }
}
fn main() {
    let mut args = std::env::args_os().skip(1);
    if let Some(path) = args.next() {
        let path = if path == "--snapshot" {
            args.next().expect("expected a file path")
        } else {
            path
        };
        let theme = args
            .next()
            .map(|s| {
                Theme::ALL
                    .into_iter()
                    .find(|t| t.name().eq_ignore_ascii_case(&s.to_string_lossy()))
                    .expect("expected theme")
            })
            .unwrap_or_default();
        snapshot(path, 1160, 740, 1., |gpu| Dashboard::new(gpu, theme)).unwrap()
    } else {
        window::run("Aster · Canto Dashboard", |gpu| {
            Dashboard::new(gpu, Theme::Glass)
        })
        .unwrap()
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn ranges_filtering_and_goal_validation() {
        let mut v = View::new(Theme::Glass);
        let mut ui = layout(Theme::Glass);
        ui.try_layout(1160., 740.).unwrap();
        let (x, y) = charts::plot(ui.get("line-plot").unwrap().bounds).center();
        v.pick(&ui, x, y);
        v.set("chart");
        assert_eq!(v.pin, Some(15));
        v.set("week");
        assert_eq!(v.days(), 7);
        assert!(v.pin.is_none());
        v.set("social");
        assert_eq!(v.channel, Some(1));
        v.set("social");
        assert_eq!(v.channel, None);
        v.set("goal");
        v.key(Key::Named(NamedKey::Enter));
        assert!(v.error.is_some());
        v.key(Key::Character("4300"));
        v.key(Key::Named(NamedKey::Enter));
        assert_eq!(v.goal, Some(4300.));
    }
    #[test]
    fn cards_respond_at_minimum_window_size() {
        for t in Theme::ALL {
            let mut ui = layout(t);
            for (w, h) in [(880., 660.), (1160., 740.), (1700., 970.)] {
                ui.try_layout(w, h).unwrap();
                for id in ["revenue", "week", "web", "chart", "theme", "goal"] {
                    let r = ui.get(id).unwrap().bounds;
                    assert!(
                        r.w > 0.
                            && r.h > 0.
                            && r.x >= 0.
                            && r.x + r.w <= w
                            && r.y >= 0.
                            && r.y + r.h <= h,
                        "{id} {r:?}"
                    );
                    let (x, y) = r.center();
                    ui.pointer(x, y, Pointer::Down);
                    assert_eq!(
                        ui.pointer(x, y, Pointer::Up),
                        Some(Action::Click(id.into()))
                    );
                }
            }
        }
    }
}
