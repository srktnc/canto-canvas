//! Run with cargo run --example shader, or add -- target/aurora.png for a still.
use canto_canvas::{
    paint::Canvas,
    shader::{Shader, ShaderParams},
    snapshot,
    ui::Ui,
    window::{self, Gpu, Scene},
};
use std::time::Instant;
use winit::{
    event::{ElementState, WindowEvent},
    keyboard::{Key, NamedKey},
    window::Window,
};

struct Aurora {
    canvas: Canvas,
    ui: Ui,
    shader: Shader,
    image: wgpu::Texture,
    frame: ShaderParams,
    last: Option<Instant>,
    paused: bool,
}

impl Aurora {
    fn new(gpu: &Gpu) -> Self {
        let mut canvas = Canvas::new(gpu);
        let shader = Shader::new(
            gpu,
            include_str!("aurora.wgsl"),
            wgpu::TextureFormat::Rgba8Unorm,
        )
        .expect("compile aurora");
        let image = shader.image(gpu, &mut canvas, "sky", 1600, 1000).unwrap();
        let ui = Ui::parse(include_str!("scene.ui"), include_str!("scene.css")).unwrap();
        Self {
            canvas,
            ui,
            shader,
            image,
            frame: ShaderParams::default(),
            last: None,
            paused: false,
        }
    }
}
impl Scene for Aurora {
    fn render(&mut self, gpu: &Gpu, target: &wgpu::Texture, scale: f32) {
        let now = Instant::now();
        if let Some(last) = self.last.replace(now)
            && !self.paused
        {
            self.frame.time += (now - last).as_secs_f32();
        }
        self.frame.scale = scale;
        self.shader.render(gpu, &self.image, self.frame).unwrap();
        self.canvas.frame(gpu, target, scale, |c, r| {
            self.ui.layout(r.w, r.h);
            self.ui.draw(c, |_, _| {});
        });
    }
    fn animating(&self) -> bool {
        !self.paused || self.ui.animating()
    }
    fn event(&mut self, w: &Window, e: WindowEvent) {
        match e {
            WindowEvent::CursorMoved { position, .. } => {
                let size = w.inner_size();
                self.frame.pointer = [
                    position.x as f32 / size.width.max(1) as f32,
                    position.y as f32 / size.height.max(1) as f32,
                ];
            }
            WindowEvent::KeyboardInput { event, .. }
                if !event.repeat
                    && event.state == ElementState::Pressed
                    && event.logical_key == Key::Named(NamedKey::Space) =>
            {
                self.paused = !self.paused;
                self.last = None;
                self.ui.get_mut("transport").unwrap().text = if self.paused {
                    "Space to resume"
                } else {
                    "Space to pause"
                }
                .into();
            }
            _ => return,
        }
        w.request_redraw();
    }
}
fn main() {
    if let Some(path) = std::env::args_os().nth(1) {
        snapshot(path, 1160, 740, 1., Aurora::new).unwrap()
    } else {
        window::run("Canto Canvas · Aurora", Aurora::new).unwrap()
    }
}
