//! Run with cargo run --example shader, or add -- target/aurora.png for a still.
use canto_canvas::{
    paint::Canvas,
    shader::{Camera, ProjectedPlane, Shader, ShaderParams},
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
    project: bool,
    plane: Option<ProjectedPlane>,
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
            project: false,
            plane: None,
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
        let output = if self.project {
            if self
                .plane
                .as_ref()
                .is_none_or(|p| p.source().size() != target.size())
            {
                self.plane = Some(ProjectedPlane::new(gpu, target).unwrap());
            }
            self.plane.as_ref().unwrap().source()
        } else {
            target
        };
        self.canvas.frame(gpu, output, scale, |c, r| {
            self.ui.layout(r.w, r.h);
            self.ui.draw(c, |_, _| {});
        });
        if self.project {
            let [x, y] = self.frame.pointer;
            let camera = Camera {
                rotation: [0.12 + (y - 0.5) * 0.42, -0.32 + (x - 0.5) * 0.75],
                depth: 0.,
                focal: target.width() as f32 * 1.9,
                scale: 0.8,
                clear: wgpu::Color {
                    r: 0.026,
                    g: 0.035,
                    b: 0.078,
                    a: 1.,
                },
            };
            self.plane
                .as_ref()
                .unwrap()
                .render(gpu, target, camera)
                .unwrap();
        }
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
                    && matches!(event.logical_key.as_ref(), Key::Character("p" | "P")) =>
            {
                self.project = !self.project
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
    let mut args = std::env::args_os().skip(1);
    let mut project = false;
    let path = args.find(|s| {
        if s == "--plane" {
            project = true;
            false
        } else {
            true
        }
    });
    let init = |gpu: &Gpu| {
        let mut scene = Aurora::new(gpu);
        scene.project = project;
        scene
    };
    if let Some(path) = path {
        snapshot(path, 1160, 740, 1., init).unwrap()
    } else {
        window::run("Canto Canvas · Aurora", init).unwrap()
    }
}
