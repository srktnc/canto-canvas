//! Run with cargo run --example shader, or add -- target/aurora.png for a still.
use canto_canvas::{
    paint::Canvas,
    shader::{ProjectedPlane, Shader, ShaderParams},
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
    fn update_label(&mut self) {
        self.ui.get_mut("transport").unwrap().text = if self.paused {
            "Space to resume"
        } else {
            "Space to pause"
        }
        .into()
    }
    fn scene(project: bool) -> Ui {
        let css = if project {
            concat!(include_str!("scene.css"), "\n", include_str!("plane.css"))
        } else {
            include_str!("scene.css")
        };
        Ui::parse(
            include_str!("scene.ui"),
            &canto_canvas::shadcn::DARK.application(css),
        )
        .unwrap()
    }
    fn new(gpu: &Gpu, project: bool) -> Self {
        let mut canvas = Canvas::new(gpu);
        let shader = Shader::new(
            gpu,
            include_str!("aurora.wgsl"),
            wgpu::TextureFormat::Rgba8Unorm,
        )
        .expect("compile aurora");
        let image = shader.image(gpu, &mut canvas, "sky", 1600, 1000).unwrap();
        let ui = Self::scene(project);
        Self {
            canvas,
            ui,
            shader,
            image,
            frame: ShaderParams::default(),
            last: None,
            paused: false,
            project,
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
            let mut camera = self
                .ui
                .projection(scale)
                .expect("plane.css root projection");
            camera.clear = wgpu::Color {
                r: 0.026,
                g: 0.035,
                b: 0.078,
                a: 1.,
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
                let mut point = [position.x as f32, position.y as f32];
                if self.project
                    && let Some(camera) = self.ui.projection(self.frame.scale)
                {
                    let Some(mapped) = camera.unproject([size.width, size.height], point) else {
                        return;
                    };
                    point = mapped;
                }
                self.frame.pointer = [
                    point[0] / size.width.max(1) as f32,
                    point[1] / size.height.max(1) as f32,
                ];
            }
            WindowEvent::KeyboardInput { event, .. }
                if !event.repeat
                    && event.state == ElementState::Pressed
                    && matches!(event.logical_key.as_ref(), Key::Character("p" | "P")) =>
            {
                self.project = !self.project;
                self.ui = Self::scene(self.project);
                self.update_label();
            }
            WindowEvent::KeyboardInput { event, .. }
                if !event.repeat
                    && event.state == ElementState::Pressed
                    && event.logical_key == Key::Named(NamedKey::Space) =>
            {
                self.paused = !self.paused;
                self.last = None;
                self.update_label();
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
    let init = |gpu: &Gpu| Aurora::new(gpu, project);
    if let Some(path) = path {
        snapshot(path, 1160, 740, 1., init).unwrap()
    } else {
        window::run("Canto Canvas · Aurora", init).unwrap()
    }
}
