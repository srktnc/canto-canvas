//! Interactive library sampler. No external files or network access.
use canto_canvas::{
    inspector::Inspector,
    paint::*,
    prelude::*,
    snapshot,
    ui::text::{Paragraph, SpanStyle},
    window::{self, Gpu, Scene},
};
use std::{f32::consts::TAU, time::Instant};
use winit::{
    event::{MouseButton, WindowEvent},
    window::Window,
};

const COLORS: [[&str; 5]; 3] = [
    ["111636", "5155cf", "9deaff", "b49aff", "fd97b3"],
    ["341426", "c03753", "ffdf95", "ff885f", "ff5897"],
    ["082b29", "117568", "e4fa94", "73efba", "72bcff"],
];
struct Model {
    ui: Ui,
    events: Events,
    palette: usize,
    serif: bool,
    paused: bool,
    lines: usize,
}
impl Model {
    fn new() -> Self {
        let ui = Ui::parse(
            include_str!("view.ui"),
            &canto_canvas::shadcn::LIGHT.application(include_str!("view.css")),
        )
        .unwrap();
        let mut m = Self {
            ui,
            events: Events::default(),
            palette: 0,
            serif: true,
            paused: false,
            lines: 60,
        };
        m.reset();
        m
    }
    fn reset(&mut self) {
        self.ui.get_mut("size").unwrap().value = 0.625;
        self.ui.get_mut("density").unwrap().value = 0.6;
        self.palette = 0;
        self.serif = true;
        self.paused = false;
        self.sync();
    }
    fn sync(&mut self) {
        let ui = &mut self.ui;
        let palette = COLORS[self.palette];
        for (i, name) in ["--paper", "--accent", "--tone"].iter().enumerate() {
            ui.set_variable("lab", name, &format!("#{}", palette[i]))
                .unwrap();
        }
        for (i, name) in ["ocean", "sun", "leaf"].iter().enumerate() {
            ui.toggle_class(name, "chosen", i == self.palette);
        }
        ui.toggle_class("serif", "chosen", self.serif);
        ui.toggle_class("sans", "chosen", !self.serif);
        ui.toggle_class("name", "sans", !self.serif);
        let size = (42. + 48. * ui.get("size").unwrap().value).round();
        self.lines = 20 + (ui.get("density").unwrap().value * 80.).round() as usize;
        ui.set_property("name", "font-size", &format!("{size}px"))
            .unwrap();
        ui.set_text("points", &format!("{size} px"));
        ui.set_text("count", &self.lines.to_string());
        ui.set_text("edition", &format!("0{}   /   03", self.palette + 1));
        ui.set_text("name", ["Yörünge", "Günbatımı", "Orman"][self.palette]);
        ui.set_text(
            "play",
            if self.paused {
                "Hareketi başlat"
            } else {
                "Hareketi durdur"
            },
        );
        ui.set_reduced_motion(self.paused);
        let mut p = Paragraph::new();
        p.push_text(
            ["Okyanus", "Mercan", "Yosun"][self.palette],
            SpanStyle {
                weight: Some(720.),
                color: Some(Color::hex(palette[2])),
                ..Default::default()
            },
        )
        .push_text(" paletiyle çizilmiş ", SpanStyle::default())
        .push_text(
            &format!("{} halka", self.lines),
            SpanStyle {
                weight: Some(720.),
                ..Default::default()
            },
        )
        .push_text(". Metni seçmek için sürükle.", SpanStyle::default());
        ui.set_paragraph("description", p).unwrap();
    }
    fn action(&mut self, action: Action) {
        if let Action::Click(id) = action {
            match id.as_str() {
                "play" => self.paused = !self.paused,
                "reset" => return self.reset(),
                "serif" => self.serif = true,
                "sans" => self.serif = false,
                "ocean" => self.palette = 0,
                "sun" => self.palette = 1,
                "leaf" => self.palette = 2,
                _ => return,
            }
        }
        self.sync()
    }
}
fn art(c: &mut Canvas, r: Rect, t: f32, lines: usize, colors: [&str; 5]) {
    let (cx, cy) = r.center();
    let size = (r.h * 0.45).min(r.w * 0.39);
    let mut paint = Paint::linear_gradient_stops(
        cx - size,
        cy + size,
        cx + size,
        cy - size,
        [
            (0., Color::hex(colors[4])),
            (0.49, Color::hex(colors[3])),
            (1., Color::hex(colors[2])),
        ],
    );
    paint.set_line_width(1.25);
    for i in 0..lines {
        let a = i as f32 * TAU / lines as f32;
        let phi = a + t * 0.28;
        let mut path = Path::new();
        for j in 0..=96 {
            let u = j as f32 * TAU / 96.;
            let radial = 0.64 + 0.27 * (u + phi).cos() + 0.1 * (3. * phi + t * 0.6).cos();
            let x = radial * phi.cos() - 0.20 * (u - t * 0.35).sin() * phi.sin();
            let y = radial * phi.sin() + 0.20 * (u - t * 0.35).sin() * phi.cos();
            let z = 0.43 * (u + phi).sin() + 0.23 * (3. * phi + t * 0.6).sin();
            let (x, y) = (
                cx + size * (1.27 * x - 0.42 * y),
                cy + size * (0.21 * x + 0.56 * y + 0.79 * z),
            );
            if j == 0 {
                path.move_to(x, y)
            } else {
                path.line_to(x, y)
            }
        }
        c.vg.stroke_path(&path, &paint)
    }
}
struct Lab {
    canvas: Canvas,
    model: Model,
    cursor: (f32, f32),
    t: f32,
    last: Instant,
    inspect: Inspector,
    mods: ModifiersState,
}
impl Lab {
    fn new(g: &Gpu) -> Self {
        Self {
            canvas: Canvas::new(g),
            model: Model::new(),
            cursor: (0., 0.),
            t: 0.,
            last: Instant::now(),
            inspect: Default::default(),
            mods: ModifiersState::default(),
        }
    }
}
impl Scene for Lab {
    fn animating(&self) -> bool {
        !self.model.paused || self.model.ui.animating()
    }
    fn render(&mut self, g: &Gpu, target: &wgpu::Texture, scale: f32) {
        let now = Instant::now();
        if !self.model.paused {
            self.t += (now - self.last).as_secs_f32().min(0.05)
        }
        self.last = now;
        let m = &mut self.model;
        self.canvas.frame(g, target, scale, |c, r| {
            m.ui.try_layout(r.w, r.h).unwrap();
            m.ui.draw(c, |c, el| {
                let b = el.bounds;
                let (x, y) = b.center();
                match el.id.as_str() {
                    "art" => art(c, b, self.t, m.lines, COLORS[m.palette]),
                    "logo" => {
                        for i in 0..3 {
                            c.dot(
                                x - 8. + i as f32 * 8.,
                                y,
                                9.,
                                Color::hex(COLORS[m.palette][4 - i]),
                            );
                        }
                    }
                    id => {
                        if let Some(i) = id
                            .strip_prefix("swatch")
                            .and_then(|s| s.parse::<usize>().ok())
                        {
                            for j in 0..3 {
                                c.dot(
                                    x + 12. * (j as f32 - 1.),
                                    y,
                                    9.,
                                    Color::hex(COLORS[i][2 + j]),
                                );
                            }
                        }
                    }
                }
            });
            self.inspect.draw(c, r, &m.ui, self.cursor, now.elapsed());
        });
    }
    fn event(&mut self, w: &Window, e: WindowEvent) {
        let m = &mut self.model;
        let a = match e {
            WindowEvent::CursorMoved { position, .. } => {
                let p = position.to_logical::<f32>(w.scale_factor());
                self.cursor = (p.x, p.y);
                w.set_cursor(m.ui.cursor_at(p.x, p.y));
                m.events.pointer(&mut m.ui, p.x, p.y, Pointer::Move)
            }
            WindowEvent::MouseInput {
                state,
                button: MouseButton::Left,
                ..
            } => m.events.pointer(
                &mut m.ui,
                self.cursor.0,
                self.cursor.1,
                if state.is_pressed() {
                    Pointer::Down
                } else {
                    Pointer::Up
                },
            ),
            WindowEvent::ModifiersChanged(state) => {
                self.mods = state.state();
                return;
            }
            WindowEvent::KeyboardInput { event, .. } if !event.repeat => {
                if event.logical_key == Key::Named(NamedKey::F2) && event.state.is_pressed() {
                    self.inspect.toggle_performance();
                    None
                } else {
                    m.events.key(
                        &mut m.ui,
                        event.logical_key,
                        self.mods,
                        event.state.is_pressed(),
                    )
                }
            }
            WindowEvent::Focused(false) => {
                m.events.cancel(&mut m.ui);
                None
            }
            _ => return,
        };
        if let Some(Action::Click(id)) = &a
            && id == "stats"
        {
            self.inspect.toggle_performance()
        } else if let Some(a) = a {
            m.action(a)
        }
        w.request_redraw()
    }
}
fn main() {
    if let Some(file) = std::env::args_os().nth(1) {
        snapshot(file, 1100, 720, 1., |g| {
            let mut lab = Lab::new(g);
            lab.model.paused = true;
            lab.t = 1.;
            lab
        })
        .unwrap()
    } else {
        window::run("Canto Lab", Lab::new).unwrap()
    }
}

#[test]
fn switches_palette_and_font_with_pointer_and_keyboard() {
    let mut model = Model::new();
    for (w, h) in [(880., 660.), (1100., 720.), (1440., 900.)] {
        model.ui.try_layout(w, h).unwrap();
        for id in ["play", "description", "size", "reset"] {
            let r = model.ui.get(id).unwrap().bounds;
            assert!(
                r.x >= 0. && r.y >= 0. && r.x + r.w <= w && r.y + r.h <= h,
                "{id} {r:?}"
            );
        }
    }
    let (x, y) = model.ui.get("sun").unwrap().bounds.center();
    model.events.pointer(&mut model.ui, x, y, Pointer::Down);
    let click = model
        .events
        .pointer(&mut model.ui, x, y, Pointer::Up)
        .unwrap();
    model.action(click);
    assert_eq!(model.ui.get("name").unwrap().text, "Günbatımı");
    assert!(model.events.focus(&mut model.ui, "sans"));
    let click = model
        .events
        .key(
            &mut model.ui,
            Key::Named(NamedKey::Enter),
            ModifiersState::empty(),
            true,
        )
        .unwrap();
    model.action(click);
    assert!(!model.serif);
    model.action(Action::Click("play".into()));
    assert!(model.ui.reduced_motion());
    model.reset();
    assert_eq!(model.ui.get("name").unwrap().text, "Yörünge");
}
