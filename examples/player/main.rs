use canto_canvas::{
    paint::*,
    player::Track,
    shader::{Shader, ShaderParams},
    snapshot,
    ui::{Action, Pointer, Ui},
    window::{self, Gpu, Scene},
};
use std::{
    path::PathBuf,
    time::{Duration, Instant},
};
use winit::{
    event::{ElementState, MouseButton, WindowEvent},
    keyboard::{Key, NamedKey},
    window::Window,
};
const FILES: &[&str] = &["wav", "mp3", "flac", "ogg", "m4a"];
fn clock(t: Duration) -> String {
    let s = t.as_secs();
    format!("{:02}:{:02}", s / 60, s % 60)
}
fn icon(path: &str) -> Vec<u8> {
    format!(r#"<svg xmlns="http://www.w3.org/2000/svg" width="48" height="48" viewBox="0 0 24 24"><path fill="{}" d="{}"/></svg>"#,if path.contains("M6"){"rgb(34,22,44)"}else{"white"},path).into_bytes()
}
struct Deck {
    canvas: Canvas,
    ui: Ui,
    atlas: Atlas,
    shader: Shader,
    cover: wgpu::Texture,
    tracks: Vec<PathBuf>,
    track: Option<Track>,
    index: usize,
    cursor: (f32, f32),
    volume: f32,
    error: String,
    start: Instant,
}
impl Deck {
    fn new(gpu: &Gpu) -> Self {
        let mut canvas = Canvas::new(gpu);
        let atlas = Atlas::load(
            &mut canvas,
            &[
                &icon("M6 3L21 12L6 21Z"),
                &icon("M6 4H10V20H6Z M14 4H18V20H14Z"),
                &icon("M4 5H7V19H4Z M20 5L8 12L20 19Z"),
                &icon("M17 5H20V19H17Z M4 5L16 12L4 19Z"),
            ],
        )
        .unwrap();
        let shader = Shader::new(
            gpu,
            include_str!("cover.wgsl"),
            wgpu::TextureFormat::Rgba8Unorm,
        )
        .unwrap();
        let cover = shader.image(gpu, &mut canvas, "cover", 800, 800).unwrap();
        let ui = Ui::parse(
            include_str!("player.ui"),
            &canto_canvas::shadcn::DARK.application(include_str!("player.css")),
        )
        .unwrap();
        Self {
            canvas,
            ui,
            atlas,
            shader,
            cover,
            tracks: vec![],
            index: 0,
            track: None,
            cursor: (-1., -1.),
            volume: 0.55,
            error: String::new(),
            start: Instant::now(),
        }
    }
    fn load(&mut self, index: usize) -> bool {
        let Some(path) = self.tracks.get(index) else {
            return false;
        };
        match Track::open(path) {
            Ok(t) => {
                t.set_volume(self.volume);
                self.error.clear();
                self.index = index;
                self.track = Some(t);
                true
            }
            Err(e) => {
                self.error = e;
                false
            }
        }
    }
    fn add(&mut self, items: Vec<PathBuf>) {
        let start = self.tracks.len();
        self.tracks.extend(items.into_iter().filter(|p| {
            p.is_file()
                && p.extension()
                    .and_then(|s| s.to_str())
                    .is_some_and(|ext| FILES.iter().any(|f| ext.eq_ignore_ascii_case(f)))
        }));
        if !self.load(start) {
            self.tracks.truncate(start);
            if self.error.is_empty() {
                self.error = "Unsupported file. Try MP3, FLAC, Ogg or WAV.".into()
            }
        }
    }
    fn switch(&mut self, step: isize) {
        if self.tracks.is_empty() {
            return;
        }
        let active = self.playing();
        let n = (self.index as isize + step).rem_euclid(self.tracks.len() as isize) as usize;
        if self.load(n) && active {
            self.track.as_ref().unwrap().toggle()
        }
    }
    fn playing(&self) -> bool {
        self.track.as_ref().is_some_and(Track::playing)
    }
    fn action(&mut self, act: Action) {
        match act {
            Action::Click(id) if id == "open" || self.track.is_none() => {
                if let Some(paths) = rfd::FileDialog::new()
                    .add_filter("Audio", FILES)
                    .pick_files()
                {
                    self.add(paths)
                }
            }
            Action::Click(id) if id == "prev" => self.switch(-1),
            Action::Click(id) if id == "next" => self.switch(1),
            Action::Click(id) if id == "play" => {
                if self.track.as_ref().is_some_and(Track::finished) && !self.load(self.index) {
                    return;
                }
                if let Some(t) = &self.track {
                    t.toggle()
                }
            }
            Action::Slide(id, v) if id == "volume" => {
                self.volume = v;
                if let Some(t) = &self.track {
                    t.set_volume(v)
                }
            }
            Action::Slide(id, v) if id == "seek" => {
                if let Some(t) = &self.track
                    && let Err(e) = t.seek(v)
                {
                    self.error = e
                }
            }
            _ => (),
        }
    }
}
impl Scene for Deck {
    fn event(&mut self, w: &Window, e: WindowEvent) {
        let p = match e {
            WindowEvent::DroppedFile(f) => {
                self.add(vec![f]);
                None
            }
            WindowEvent::CursorMoved { position, .. } => {
                let p = position.to_logical::<f32>(w.scale_factor());
                self.cursor = (p.x, p.y);
                Some(Pointer::Move)
            }
            WindowEvent::MouseInput {
                button: MouseButton::Left,
                state,
                ..
            } => Some(if state == ElementState::Pressed {
                Pointer::Down
            } else {
                Pointer::Up
            }),
            WindowEvent::KeyboardInput { event, .. }
                if event.state.is_pressed() && !event.repeat =>
            {
                match event.logical_key {
                    Key::Named(NamedKey::Space) => self.action(Action::Click("play".into())),
                    Key::Named(NamedKey::ArrowRight) => self.switch(1),
                    Key::Named(NamedKey::ArrowLeft) => self.switch(-1),
                    _ => return,
                }
                None
            }
            WindowEvent::Focused(false) | WindowEvent::CursorLeft { .. } => {
                self.ui.cancel();
                None
            }
            _ => return,
        };
        if let Some(p) = p
            && let Some(a) = self.ui.pointer(self.cursor.0, self.cursor.1, p)
        {
            self.action(a)
        }
        w.request_redraw();
    }
    fn render(&mut self, g: &Gpu, target: &wgpu::Texture, scale: f32) {
        let playing = self.playing();
        let elapsed = self.track.as_ref().map_or(Duration::ZERO, Track::elapsed);
        let duration = self.track.as_ref().and_then(|t| t.duration);
        if let Some(t) = &self.track {
            self.ui.get_mut("track").unwrap().text = t.title.clone();
            self.ui.get_mut("info").unwrap().text = format!(
                "Track {} of {}   /   {}",
                self.index + 1,
                self.tracks.len(),
                if playing { "Playing" } else { "Press play" }
            );
        }
        if !self.error.is_empty() {
            self.ui.get_mut("info").unwrap().text = self.error.chars().take(45).collect()
        }
        self.ui.get_mut("level").unwrap().text = format!("{}%", (self.volume * 100.).round());
        self.ui.get_mut("volume").unwrap().value = self.volume;
        self.ui.get_mut("elapsed").unwrap().text = clock(elapsed);
        self.ui.get_mut("duration").unwrap().text =
            duration.map(clock).unwrap_or_else(|| "--:--".into());
        self.ui.get_mut("seek").unwrap().value = duration
            .filter(|t| !t.is_zero())
            .map_or(0., |t| elapsed.as_secs_f32() / t.as_secs_f32());
        self.shader
            .render(
                g,
                &self.cover,
                ShaderParams {
                    time: elapsed.as_secs_f32(),
                    ..Default::default()
                },
            )
            .unwrap();
        self.canvas.frame(g, target, scale, |c, r| {
            self.ui.layout(r.w, r.h);
            self.ui.draw_at(c, self.start.elapsed(), |c, el| {
                let (x, y) = el.bounds.center();
                let a = Rect::new(x - 12., y - 12., 24., 24.);
                let id = match el.id.as_str() {
                    "previous" => 2,
                    "forward" => 3,
                    _ => playing as usize,
                };
                c.rect(a, 0., &self.atlas.paint(id, a, 1.).unwrap())
            });
        });
    }
    fn animating(&self) -> bool {
        self.playing() || self.ui.animating()
    }
}
fn main() {
    if let Some(file) = std::env::args_os().nth(1) {
        snapshot(file, 1160, 740, 1., Deck::new).unwrap()
    } else {
        window::run("Canto Canvas · Wave Deck", Deck::new).unwrap()
    }
}
