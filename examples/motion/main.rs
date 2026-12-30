//! Interactive motion editor. Drag the blossom or the two interior diamond keys.
use canto_canvas::{
    choreography::{DragSpring, LottieTransform, Morph, Timeline},
    paint::{Align, Canvas, Color, Paint, Rect},
    shader::{Shader, ShaderParams},
    snapshot,
    stylesheet::Stylesheet,
    ui::Ui,
    window::{self, Gpu, Scene},
};
use std::{f32::consts::TAU, time::Instant};
use winit::{
    event::{ElementState, MouseButton, WindowEvent},
    keyboard::{Key, NamedKey},
    window::Window,
};
const LOOP: f32 = 6.;
const STAGGER: f32 = 0.095;
const FIRST: f32 = 1.55;
const SECOND: f32 = 4.05;
fn track(k1: f32, k2: f32) -> Timeline {
    let mut t = Timeline::default();
    for (time, value) in [(0., 0.), (k1, 1.), (k2, 0.35), (LOOP, 0.)] {
        t.key(time, value, "ease-in-out").unwrap();
    }
    t
}
fn petal() -> Morph {
    Morph::new(
        "M0 -8 C-42 -48 -45 -102 0 -124 C45 -102 42 -48 0 -8 Z",
        "M0 -8 C-122 -55 -53 -191 0 -220 C53 -191 122 -55 0 -8 Z",
    )
    .unwrap()
}
struct Study {
    ui: Ui,
    canvas: Canvas,
    shader: Shader,
    texture: wgpu::Texture,
    shape: Morph,
    spin: LottieTransform,
    track: Timeline,
    keys: [f32; 2],
    spring: DragSpring,
    time: f32,
    playing: bool,
    last: Instant,
    epoch: Instant,
    cursor: [f32; 2],
    drag: Option<Drag>,
    gliding: bool,
    touch: Option<u64>,
}
#[derive(Clone, Copy)]
enum Drag {
    Flower([f32; 2]),
    Key(usize),
    Scrub,
}
fn scene() -> Ui {
    Stylesheet::with_resolver("scene.css", |path| {
        let data: &[u8] = match path.to_str() {
            Some("scene.css") => include_bytes!("scene.css"),
            Some("base.css") => include_bytes!("base.css"),
            Some("../../fonts/dmserifdisplay.ttf") => canto_paint::SERIF_FONT,
            _ => return Err(format!("unknown motion asset {}", path.display())),
        };
        if path.to_str() == Some("base.css") {
            Ok(canto_canvas::shadcn::DARK
                .application(std::str::from_utf8(data).unwrap())
                .into_bytes())
        } else {
            Ok(data.to_vec())
        }
    })
    .unwrap()
    .parse(include_str!("scene.ui"))
    .unwrap()
}
impl Study {
    fn new(gpu: &Gpu) -> Self {
        let mut canvas = Canvas::new(gpu);
        let shader = Shader::new(
            gpu,
            include_str!("embers.wgsl"),
            wgpu::TextureFormat::Rgba8Unorm,
        )
        .unwrap();
        let texture = shader.image(gpu, &mut canvas, "embers", 1600, 900).unwrap();
        let ui = scene();
        Self {
            ui,
            canvas,
            shader,
            texture,
            shape: petal(),
            spin: LottieTransform::parse(include_str!("spin.json"), "Bloom").unwrap(),
            track: track(FIRST, SECOND),
            keys: [FIRST, SECOND],
            spring: DragSpring::new([0., 0.], 84., 9.).unwrap(),
            time: 1.9,
            playing: true,
            last: Instant::now(),
            epoch: Instant::now(),
            cursor: [0., 0.],
            drag: None,
            gliding: false,
            touch: None,
        }
    }
    fn drag_to(&mut self) {
        let [x, y] = self.cursor;
        match self.drag {
            Some(Drag::Flower([a, b])) => self
                .spring
                .drag([x - a, y - b], self.epoch.elapsed().as_secs_f32()),
            Some(handle) => {
                let r = self.ui.get("track").unwrap().bounds;
                let value = ((x - r.x - 10.) / (r.w - 20.)).clamp(0., 1.) * LOOP;
                if let Drag::Key(i) = handle {
                    let clipped = if i == 0 {
                        value.clamp(0.25, self.keys[1] - 0.25)
                    } else {
                        value.clamp(self.keys[0] + 0.25, LOOP - 0.25)
                    };
                    self.keys[i] = clipped;
                    self.track = track(self.keys[0], self.keys[1]);
                    self.time = clipped;
                } else {
                    self.time = value
                }
            }
            None => (),
        }
    }
    fn press(&mut self) {
        self.last = Instant::now();
        let [x, y] = self.cursor;
        let hit = self
            .ui
            .inspect_at(x, y)
            .map(|i| self.ui.elements()[i].id.as_str());
        match hit {
            Some("play") => self.playing = !self.playing,
            Some("reset") => {
                self.keys = [FIRST, SECOND];
                self.track = track(FIRST, SECOND);
                self.time = 0.;
                self.playing = true;
            }
            Some("garden") => {
                let [a, b] = self.spring.position();
                self.drag = Some(Drag::Flower([x - a, y - b]));
                self.drag_to();
            }
            Some("track") => {
                let r = self.ui.get("track").unwrap().bounds;
                self.drag = Some(
                    self.keys
                        .iter()
                        .position(|k| (x - (r.x + 10. + k / LOOP * (r.w - 20.))).abs() < 15.)
                        .map_or(Drag::Scrub, Drag::Key),
                );
                self.playing = false;
                self.drag_to();
            }
            _ => (),
        }
    }
}
fn flower(
    c: &mut Canvas,
    r: Rect,
    shape: &Morph,
    track: &Timeline,
    spin: &LottieTransform,
    time: f32,
    delta: [f32; 2],
) {
    let pose = spin.sample(time);
    let (cx, cy) = r.center();
    c.vg.save();
    c.vg.translate(cx + delta[0], cy + delta[1] - 8.);
    let s = r.h / 530.;
    c.vg.scale(s * pose.scale[0], s * pose.scale[1]);
    c.vg.rotate(pose.rotation);
    for layer in 0..17 {
        let f = layer as f32 / 16.;
        let t = (time - layer as f32 * STAGGER).rem_euclid(LOOP);
        let path = shape.sample(track.sample(t));
        let k = 1. - 0.77 * f;
        c.vg.save();
        c.vg.scale(k, k);
        c.vg.rotate(f * 1.45 + 0.15 * (time * TAU / LOOP + f * 4.).sin());
        let tint = Color::rgbaf(1., 0.36 + f * 0.49, 0.55 - 0.25 * f, 0.65 + f * 0.28);
        let mut p = Paint::linear_gradient(0., -12., 0., -190., Color::hex("9f76ff65"), tint);
        p.set_line_width(1.12 / k);
        for _ in 0..9 {
            c.vg.rotate(TAU / 9.);
            c.vg.stroke_path(&path, &p);
        }
        c.vg.restore();
    }
    for i in 0..42 {
        let rad = (i as f32).sqrt() * 2.3;
        let a = i as f32 * 2.4;
        c.dot(a.cos() * rad, a.sin() * rad, 1.1, Color::hex("ffe4a5"));
    }
    c.vg.restore();
}
fn ruler(c: &mut Canvas, r: Rect, keys: [f32; 2], time: f32) {
    let x = r.x + 10.;
    let w = r.w - 20.;
    let y = r.y + 24.;
    let at = |t: f32| x + w * t / LOOP;

    for i in 0..=60 {
        let x = at(i as f32 / 10.);
        let len = if i % 10 == 0 { 12. } else { 5. };
        c.rect(
            Rect::new(x, y + 8., 1., len),
            0.,
            &Paint::color(Color::hex("716382")),
        );
        if i % 10 == 0 {
            c.text(
                Rect::new(x - 11., y + 22., 22., 18.),
                &format!("{}s", i / 10),
                c.font(Color::hex("c2aecf"), 11., 500., false),
                Align::Center,
            );
        }
    }
    c.rect(
        Rect::new(x, y - 1., w, 2.),
        1.,
        &Paint::color(Color::hex("625271")),
    );
    c.rect(
        Rect::new(x, y - 1., w * time / LOOP, 2.),
        1.,
        &Paint::color(Color::hex("ffb98b")),
    );
    for t in keys {
        c.vg.save();
        c.vg.translate(at(t), y);
        c.vg.rotate(TAU / 8.);
        c.rect(
            Rect::new(-7., -7., 14., 14.),
            3.,
            &Paint::color(Color::hex("e2bcff")),
        );
        c.vg.restore();
    }
    c.rect(
        Rect::new(at(time) - 1., y - 17., 2., 34.),
        1.,
        &Paint::color(Color::white()),
    );
    c.dot(at(time), y - 16., 4., Color::white());
}
impl Scene for Study {
    fn render(&mut self, gpu: &Gpu, target: &wgpu::Texture, scale: f32) {
        let now = Instant::now();
        let dt = (now - self.last).as_secs_f32();
        self.last = now;
        if self.playing {
            self.time = (self.time + dt).rem_euclid(LOOP)
        }
        self.gliding = self.spring.advance_bounded(dt, [0.; 2], [0.; 2]).unwrap();
        let delta = self.spring.position();
        self.shader
            .render(
                gpu,
                &self.texture,
                ShaderParams {
                    time: self.time,
                    ..Default::default()
                },
            )
            .unwrap();
        self.ui.get_mut("time").unwrap().text = format!("{:0.2}  /  6.00 s", self.time);
        self.ui.get_mut("play").unwrap().text = if self.playing { "Pause" } else { "Play" }.into();
        self.canvas.frame(gpu, target, scale, |c, r| {
            self.ui.layout(r.w, r.h);
            self.ui.draw(c, |c, el| match el.id.as_str() {
                "garden" => flower(
                    c,
                    el.bounds,
                    &self.shape,
                    &self.track,
                    &self.spin,
                    self.time,
                    delta,
                ),
                "track" => ruler(c, el.bounds, self.keys, self.time),
                _ => (),
            })
        })
    }
    fn event(&mut self, w: &Window, e: WindowEvent) {
        match e {
            WindowEvent::CursorMoved { position, .. } => {
                let p = position.to_logical::<f32>(w.scale_factor());
                self.cursor = [p.x, p.y];
                self.ui.pointer(p.x, p.y, canto_canvas::ui::Pointer::Move);
                self.drag_to();
            }
            WindowEvent::MouseInput {
                button: MouseButton::Left,
                state: ElementState::Pressed,
                ..
            } => self.press(),
            WindowEvent::MouseInput {
                button: MouseButton::Left,
                state: ElementState::Released,
                ..
            }
            | WindowEvent::Focused(false) => {
                self.touch = None;
                if matches!(self.drag, Some(Drag::Flower(_))) {
                    self.spring.release();
                    self.gliding = true
                }
                self.drag = None;
            }
            WindowEvent::Touch(touch) => {
                use winit::event::TouchPhase;
                if touch.phase == TouchPhase::Started && self.touch.is_none() {
                    self.touch = Some(touch.id);
                }
                if self.touch != Some(touch.id) {
                    return;
                }
                let p = touch.location.to_logical::<f32>(w.scale_factor());
                self.cursor = [p.x, p.y];
                match touch.phase {
                    TouchPhase::Started => self.press(),
                    TouchPhase::Moved => self.drag_to(),
                    TouchPhase::Ended | TouchPhase::Cancelled => {
                        if matches!(self.drag, Some(Drag::Flower(_))) {
                            if touch.phase == TouchPhase::Cancelled {
                                self.spring.stop()
                            } else {
                                self.spring.release()
                            }
                            self.gliding = true;
                        }
                        self.touch = None;
                        self.drag = None;
                    }
                }
            }
            WindowEvent::KeyboardInput { event, .. }
                if !event.repeat
                    && event.state.is_pressed()
                    && event.logical_key == Key::Named(NamedKey::Space) =>
            {
                self.playing = !self.playing;
                self.last = Instant::now()
            }
            _ => return,
        }
        w.request_redraw();
    }
    fn animating(&self) -> bool {
        self.playing || self.gliding
    }
}
fn main() {
    if let Some(file) = std::env::args_os().nth(1) {
        snapshot(file, 1160, 740, 1., |gpu| {
            let mut scene = Study::new(gpu);
            scene.playing = false;
            scene
        })
        .unwrap()
    } else {
        window::run("Canto Canvas · Kinetic Bloom", Study::new).unwrap()
    }
}

#[test]
fn embedded_layers_and_tracks_pick_correctly() {
    let mut scene = scene();
    for (w, h) in [(880., 660.), (1160., 740.)] {
        scene.try_layout(w, h).unwrap();
        for name in ["play", "reset", "garden", "track"] {
            let r = scene.get(name).unwrap().bounds;
            let (x, y) = r.center();
            let i = scene.inspect_at(x, y).unwrap();
            assert_eq!(scene.elements()[i].id, name);
        }
    }
    assert!((track(FIRST, SECOND).sample(FIRST) - 1.).abs() < 0.001);
}
