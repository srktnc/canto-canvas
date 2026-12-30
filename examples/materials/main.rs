//! cargo run --example materials [-- target/materials.png]
use canto_canvas::{
    paint::Canvas,
    shader::{LIQUID, MESH, Shader, ShaderParams},
    snapshot,
    ui::Ui,
    window::{self, Gpu, Scene},
};
use std::{
    path::Path,
    time::{Duration, Instant},
};
use winit::{event::WindowEvent, window::Window};

struct Materials {
    ui: Ui,
    canvas: Canvas,
    mesh: Shader,
    liquid: Shader,
    colors: wgpu::Texture,
    output: wgpu::Texture,
    start: Instant,
    checked: Instant,
    last_edit: String,
    params: ShaderParams,
    still: bool,
}

impl Materials {
    fn new(gpu: &Gpu, still: bool) -> Self {
        let mut canvas = Canvas::new(gpu);
        let format = wgpu::TextureFormat::Rgba8Unorm;
        let mesh = Shader::new(gpu, MESH, format).unwrap();
        let colors = mesh.image(gpu, &mut canvas, "colors", 1440, 900).unwrap();
        let liquid = Shader::sampled(gpu, LIQUID, format, &colors).unwrap();
        let output = liquid.image(gpu, &mut canvas, "liquid", 1440, 900).unwrap();
        let ui = Ui::parse(
            include_str!("scene.ui"),
            &canto_canvas::shadcn::DARK.application(include_str!("scene.css")),
        )
        .unwrap();
        let start = Instant::now();
        Self {
            ui,
            canvas,
            mesh,
            liquid,
            colors,
            output,
            start,
            checked: start,
            last_edit: LIQUID.into(),
            params: ShaderParams {
                pointer: [0.69, 0.48],
                ..Default::default()
            },
            still,
        }
    }
    fn poll_edit(&mut self, gpu: &Gpu) {
        if self.checked.elapsed() < Duration::from_millis(400) {
            return;
        }
        self.checked = Instant::now();
        let path = Path::new(env!("CARGO_MANIFEST_DIR"))
            .join("crates/graphics/canto-shader/src/liquid.wgsl");
        if let Ok(code) = std::fs::read_to_string(path)
            && self.last_edit != code
        {
            self.last_edit = code;
            if let Err(error) = self.liquid.reload(gpu, &self.last_edit) {
                eprintln!("Keeping previous lens shader. {error}");
            }
        }
    }
}
impl Scene for Materials {
    fn render(&mut self, gpu: &Gpu, target: &wgpu::Texture, scale: f32) {
        if !self.still {
            self.poll_edit(gpu);
            self.params.time = self.start.elapsed().as_secs_f32();
        }
        self.mesh.render(gpu, &self.colors, self.params).unwrap();
        self.liquid.render(gpu, &self.output, self.params).unwrap();
        self.canvas.frame(gpu, target, scale, |c, r| {
            self.ui.layout(r.w, r.h);
            self.ui.draw(c, |_, _| {});
        });
    }
    fn animating(&self) -> bool {
        !self.still
    }
    fn event(&mut self, window: &Window, event: WindowEvent) {
        if let WindowEvent::CursorMoved { position, .. } = event {
            let s = window.inner_size();
            self.params.pointer = [
                position.x as f32 / s.width.max(1) as f32,
                position.y as f32 / s.height.max(1) as f32,
            ];
        }
    }
}

fn main() {
    if let Some(file) = std::env::args_os().nth(1) {
        snapshot(file, 1152, 720, 1., |gpu| Materials::new(gpu, true)).unwrap();
    } else {
        window::run("Canto Canvas · Liquid light", |gpu| {
            Materials::new(gpu, false)
        })
        .unwrap();
    }
}
