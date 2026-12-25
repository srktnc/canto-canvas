//! Ordered instances for solid rounded rectangles. A batch never crosses a
//! vector layer, clip, or custom callback.
use super::{Color, Rect};
use femtovg::Transform2D;
use wgpu::{Device, Queue, Texture, TextureFormat};

const WORDS: usize = 18;
type Instance = [[u8; 4]; WORDS];
const STRIDE: u64 = std::mem::size_of::<Instance>() as u64;

#[derive(Clone, Copy)]
pub(crate) struct SolidBox {
    pub rect: Rect,
    pub radius: f32,
    pub fill: Color,
    pub stroke: Color,
    pub width: f32,
}
impl SolidBox {
    pub fn transformed(mut self, m: Transform2D, scale: f32, target: &Texture) -> Option<Instance> {
        let [a, b, c, d, _, _] = m.0;
        let k = a.hypot(b);
        // SDF distances are isotropic. Skew, reflections and nonuniform
        // scaling stay on the vector path.
        if k < 0.0001 || (a - d).abs() > 0.00001 * k || (b + c).abs() > 0.00001 * k {
            return None;
        }
        let r = self.rect;
        if !(r.w > 0. && r.h > 0.) {
            return None;
        }
        let (x, y) = r.center();
        let (x, y) = m.transform_point(x, y);
        let (sx, sy) = (2. / target.width() as f32, -2. / target.height() as f32);
        let unit = k * scale;
        let limit = 0.5 * r.w.min(r.h);
        self.radius = self.radius.min(limit);
        self.width = self.width.min(limit);
        let f = self.fill;
        let s = self.stroke;
        Some(
            [
                x * scale * sx - 1.,
                y * scale * sy + 1.,
                r.w * unit * 0.5,
                r.h * unit * 0.5,
                sx * a / k,
                sy * b / k,
                sx * c / k,
                sy * d / k,
                self.radius * unit,
                self.width * unit,
                f.r * f.a,
                f.g * f.a,
                f.b * f.a,
                f.a,
                s.r * s.a,
                s.g * s.a,
                s.b * s.a,
                s.a,
            ]
            .map(f32::to_ne_bytes),
        )
    }
}

struct Pipeline {
    format: TextureFormat,
    pipeline: wgpu::RenderPipeline,
    buffer: wgpu::Buffer,
}
impl Pipeline {
    fn buffer(device: &Device, count: usize) -> wgpu::Buffer {
        device.create_buffer(&wgpu::BufferDescriptor {
            label: Some("Canto box instances"),
            size: STRIDE * count.next_power_of_two() as u64,
            usage: wgpu::BufferUsages::VERTEX | wgpu::BufferUsages::COPY_DST,
            mapped_at_creation: false,
        })
    }
    fn new(device: &Device, format: TextureFormat, count: usize) -> Self {
        let module = device.create_shader_module(wgpu::ShaderModuleDescriptor {
            label: Some("Canto rounded boxes"),
            source: wgpu::ShaderSource::Wgsl(include_str!("boxes.wgsl").into()),
        });
        let attributes = wgpu::vertex_attr_array![
            0 => Float32x4, 1 => Float32x4, 2 => Float32x2, 3 => Float32x4, 4 => Float32x4
        ];
        let pipeline = device.create_render_pipeline(&wgpu::RenderPipelineDescriptor {
            label: Some("Canto rounded boxes"),
            layout: None,
            vertex: wgpu::VertexState {
                module: &module,
                entry_point: Some("vs"),
                compilation_options: Default::default(),
                buffers: &[Some(wgpu::VertexBufferLayout {
                    array_stride: STRIDE,
                    step_mode: wgpu::VertexStepMode::Instance,
                    attributes: &attributes,
                })],
            },
            fragment: Some(wgpu::FragmentState {
                module: &module,
                entry_point: Some("fs"),
                compilation_options: Default::default(),
                targets: &[Some(wgpu::ColorTargetState {
                    format,
                    blend: Some(wgpu::BlendState::PREMULTIPLIED_ALPHA_BLENDING),
                    write_mask: wgpu::ColorWrites::ALL,
                })],
            }),
            primitive: wgpu::PrimitiveState {
                topology: wgpu::PrimitiveTopology::TriangleStrip,
                ..Default::default()
            },
            depth_stencil: None,
            multisample: Default::default(),
            multiview_mask: None,
            cache: None,
        });
        Self {
            format,
            pipeline,
            buffer: Self::buffer(device, count),
        }
    }
}

#[derive(Default)]
pub(super) struct Boxes {
    pipeline: Option<Pipeline>,
    data: Vec<Instance>,
}
impl Boxes {
    pub fn push(&mut self, instance: Instance) {
        self.data.push(instance)
    }
    pub fn clear(&mut self) {
        self.data.clear();
    }
    pub fn len(&self) -> usize {
        self.data.len()
    }
    pub fn draw(&mut self, device: &Device, queue: &Queue, target: &Texture) {
        let n = self.data.len();
        if self
            .pipeline
            .as_ref()
            .is_none_or(|p| p.format != target.format())
        {
            self.pipeline = Some(Pipeline::new(device, target.format(), n));
        }
        let p = self.pipeline.as_mut().unwrap();
        if p.buffer.size() < n as u64 * STRIDE {
            p.buffer = Pipeline::buffer(device, n);
        }
        queue.write_buffer(&p.buffer, 0, self.data.as_flattened().as_flattened());
        let mut encoder = device.create_command_encoder(&Default::default());
        {
            let mut pass = encoder.begin_render_pass(&wgpu::RenderPassDescriptor {
                label: Some("Canto box batch"),
                color_attachments: &[Some(wgpu::RenderPassColorAttachment {
                    view: &target.create_view(&Default::default()),
                    depth_slice: None,
                    resolve_target: None,
                    ops: wgpu::Operations {
                        load: wgpu::LoadOp::Load,
                        store: wgpu::StoreOp::Store,
                    },
                })],
                ..Default::default()
            });
            pass.set_pipeline(&p.pipeline);
            pass.set_vertex_buffer(0, p.buffer.slice(..));
            pass.draw(0..4, 0..n as u32);
        }
        queue.submit([encoder.finish()]);
        self.data.clear();
    }
}
