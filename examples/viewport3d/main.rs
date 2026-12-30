//! A native .ui viewport. Drag to orbit or supply a PNG path for a still.
use canto_canvas::{
    paint::Canvas,
    shader::Viewport3D,
    snapshot,
    ui::Ui,
    window::{self, Gpu, Scene},
};
use wgpu::*;
use winit::{
    event::{MouseButton, WindowEvent},
    window::Window,
};
struct Study {
    canvas: Canvas,
    ui: Ui,
    stage: Viewport3D,
    pipeline: RenderPipeline,
    group: BindGroup,
    uniform: Buffer,
    orbit: [f32; 2],
    pointer: [f32; 2],
    drag: bool,
}
impl Study {
    fn new(g: &Gpu) -> Self {
        let mut canvas = Canvas::new(g);
        let stage = Viewport3D::new(g, &mut canvas, "basalt", [1, 1]).unwrap();
        let ui = Ui::parse(
            include_str!("scene.ui"),
            &canto_canvas::shadcn::DARK.application(include_str!("scene.css")),
        )
        .unwrap();
        let d = &g.device;
        let module = d.create_shader_module(include_wgsl!("basalt.wgsl"));
        let pipeline = d.create_render_pipeline(&RenderPipelineDescriptor {
            label: Some("Basalt"),
            layout: None,
            vertex: VertexState {
                module: &module,
                entry_point: Some("vertex"),
                buffers: &[],
                compilation_options: Default::default(),
            },
            fragment: Some(FragmentState {
                module: &module,
                entry_point: Some("fragment"),
                targets: &[Some(Viewport3D::FORMAT.into())],
                compilation_options: Default::default(),
            }),
            depth_stencil: Some(DepthStencilState {
                format: Viewport3D::DEPTH,
                depth_write_enabled: Some(true),
                depth_compare: Some(CompareFunction::Less),
                stencil: Default::default(),
                bias: Default::default(),
            }),
            primitive: Default::default(),
            multisample: Default::default(),
            multiview_mask: None,
            cache: None,
        });
        let uniform = d.create_buffer(&BufferDescriptor {
            label: None,
            size: 16,
            usage: BufferUsages::UNIFORM | BufferUsages::COPY_DST,
            mapped_at_creation: false,
        });
        let group = d.create_bind_group(&BindGroupDescriptor {
            label: None,
            layout: &pipeline.get_bind_group_layout(0),
            entries: &[BindGroupEntry {
                binding: 0,
                resource: uniform.as_entire_binding(),
            }],
        });
        Self {
            canvas,
            ui,
            stage,
            pipeline,
            group,
            uniform,
            orbit: [0.68, 0.61],
            pointer: [0.; 2],
            drag: false,
        }
    }
}
impl Scene for Study {
    fn render(&mut self, g: &Gpu, target: &Texture, scale: f32) {
        self.ui.layout(
            target.width() as f32 / scale,
            target.height() as f32 / scale,
        );
        let b = self.ui.get("stage").unwrap().bounds;
        let [w, h] = [b.w, b.h].map(|n| (n * scale).round().max(1.) as u32);
        let k = (4096. / w.max(h) as f32).min(1.);
        self.stage
            .resize(
                g,
                &mut self.canvas,
                [w, h].map(|n| (n as f32 * k).round().max(1.) as u32),
            )
            .unwrap();
        let data = [self.orbit[0], self.orbit[1], w as f32 / h as f32, 0.].map(f32::to_le_bytes);
        g.queue.write_buffer(&self.uniform, 0, data.as_flattened());
        let mut encoder = g.device.create_command_encoder(&Default::default());
        {
            let mut pass = self.stage.pass(
                &mut encoder,
                Color {
                    r: 0.10,
                    g: 0.15,
                    b: 0.17,
                    a: 1.,
                },
            );
            pass.set_pipeline(&self.pipeline);
            pass.set_bind_group(0, &self.group, &[]);
            pass.draw(0..36, 0..81);
        }
        g.queue.submit([encoder.finish()]);
        self.canvas
            .frame(g, target, scale, |c, _| self.ui.draw(c, |_, _| {}));
    }
    fn event(&mut self, w: &Window, e: WindowEvent) {
        match e {
            WindowEvent::CursorMoved { position, .. } => {
                let p = position.to_logical::<f32>(w.scale_factor());
                if self.drag {
                    self.orbit[0] += (p.x - self.pointer[0]) * 0.009;
                    self.orbit[1] =
                        (self.orbit[1] + (p.y - self.pointer[1]) * 0.008).clamp(0.08, 1.52);
                    w.request_redraw();
                }
                self.pointer = [p.x, p.y];
            }
            WindowEvent::MouseInput {
                button: MouseButton::Left,
                state,
                ..
            } => {
                let [x, y] = self.pointer;
                let b = self.ui.get("stage").unwrap().bounds;
                self.drag =
                    state.is_pressed() && x >= b.x && x < b.x + b.w && y >= b.y && y < b.y + b.h;
            }
            WindowEvent::Focused(false) => self.drag = false,
            _ => {}
        }
    }
}
fn main() {
    if let Some(path) = std::env::args_os().nth(1) {
        snapshot(path, 960, 680, 1., Study::new).unwrap()
    } else {
        window::run("Canto · Basalt", Study::new).unwrap()
    }
}

#[cfg(not(target_arch = "wasm32"))]
#[test]
#[ignore = "requires a GPU"]
fn depth_and_resize_are_stable() {
    let (g, _) = Gpu::new(&Instance::default(), None);
    let mut study = Study::new(&g);
    let original = study.stage.texture().clone();
    assert!(study.stage.resize(&g, &mut study.canvas, [0, 64]).is_err());
    assert_eq!(&original, study.stage.texture());
    assert!(
        study
            .stage
            .resize(&g, &mut study.canvas, [256, 256])
            .unwrap()
    );
    assert!(
        !study
            .stage
            .resize(&g, &mut study.canvas, [256, 256])
            .unwrap()
    );
    let data = [0.68f32, 0.61, 1., 0.].map(f32::to_le_bytes);
    g.queue.write_buffer(&study.uniform, 0, data.as_flattened());
    let draw = |reverse: bool| {
        let mut encoder = g.device.create_command_encoder(&Default::default());
        {
            let mut pass = study.stage.pass(&mut encoder, Color::BLACK);
            pass.set_pipeline(&study.pipeline);
            pass.set_bind_group(0, &study.group, &[]);
            for n in 0..81 {
                let i = if reverse { 80 - n } else { n };
                pass.draw(0..36, i..i + 1);
            }
        }
        g.queue.submit([encoder.finish()]);
        study.stage.read_rgba(&g).unwrap()
    };
    let first = draw(false);
    assert!(first.as_chunks::<4>().0.iter().filter(|p| p[0] > 0).count() > 10000);
    assert!(
        first == draw(true),
        "depth must resolve independently of draw order"
    );
    study.stage.release(&mut study.canvas).unwrap();
    assert!(study.canvas.image("basalt").is_none());
}
