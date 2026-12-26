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
    uploaded: Vec<Instance>,
    uniform: wgpu::Buffer,
    group: wgpu::BindGroup,
    offset: [f32; 2],
    bundle: Option<(usize, wgpu::RenderBundle)>,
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
    fn program(device: &Device, format: TextureFormat) -> wgpu::RenderPipeline {
        let module = device.create_shader_module(wgpu::ShaderModuleDescriptor {
            label: Some("Canto rounded boxes"),
            source: wgpu::ShaderSource::Wgsl(include_str!("boxes.wgsl").into()),
        });
        let attributes = wgpu::vertex_attr_array![
            0 => Float32x4, 1 => Float32x4, 2 => Float32x2, 3 => Float32x4, 4 => Float32x4
        ];
        device.create_render_pipeline(&wgpu::RenderPipelineDescriptor {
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
        })
    }
    fn new(
        device: &Device,
        format: TextureFormat,
        count: usize,
        pipeline: wgpu::RenderPipeline,
    ) -> Self {
        let uniform = device.create_buffer(&wgpu::BufferDescriptor {
            label: Some("Canto group translation"),
            size: 8,
            usage: wgpu::BufferUsages::UNIFORM | wgpu::BufferUsages::COPY_DST,
            mapped_at_creation: false,
        });
        let group = device.create_bind_group(&wgpu::BindGroupDescriptor {
            label: None,
            layout: &pipeline.get_bind_group_layout(0),
            entries: &[wgpu::BindGroupEntry {
                binding: 0,
                resource: uniform.as_entire_binding(),
            }],
        });
        Self {
            uniform,
            group,
            offset: [0.; 2],
            bundle: None,
            format,
            pipeline,
            buffer: Self::buffer(device, count),
            uploaded: Vec::new(),
        }
    }
}

// Only changed instances are uploaded to an existing buffer.
fn changed_range(previous: &[Instance], next: &[Instance]) -> std::ops::Range<usize> {
    let first = previous
        .iter()
        .zip(next)
        .take_while(|(a, b)| a == b)
        .count();
    let mut end = next.len();
    while end > first && previous.get(end - 1) == Some(&next[end - 1]) {
        end -= 1;
    }
    first..end
}

type RunKey = (u64, usize, u32, u32, u32, TextureFormat);
#[derive(Default)]
pub(super) struct Boxes {
    active: Option<RunKey>,
    // Least-recently used runs come first. The count cap bounds bundle metadata.
    idle: std::collections::VecDeque<(Option<RunKey>, Pipeline)>,
    budget: Option<u64>,
    program: Option<(TextureFormat, wgpu::RenderPipeline)>,
    pipeline: Option<Pipeline>,
    data: Vec<Instance>,
    #[cfg(feature = "profiling")]
    pub(super) timestamps: Option<(wgpu::QuerySet, wgpu::Buffer)>,
}
impl Boxes {
    fn idle_bytes(&self) -> u64 {
        self.idle.iter().map(|(_, p)| p.buffer.size()).sum()
    }
    pub fn resident_bytes(&self) -> u64 {
        self.idle_bytes() + self.pipeline.as_ref().map_or(0, |p| p.buffer.size())
    }
    pub fn set_budget(&mut self, bytes: u64) {
        self.budget = Some(bytes);
        self.trim();
    }
    fn trim(&mut self) {
        while self.idle.len() > 7 || self.idle_bytes() > self.budget.unwrap_or(16 * 1024 * 1024) {
            self.idle.pop_front();
        }
    }
    pub fn abandon(&mut self) {
        self.data.clear();
        self.active = None;
    }
    pub fn select(&mut self, key: Option<RunKey>) -> bool {
        if self.active == key {
            return key.is_some();
        }
        // Keep a scratch slot for transient runs between retained groups.
        // A scratch hit only reuses storage, never the instance contents.
        let hit = self
            .idle
            .iter()
            .position(|(stored, _)| *stored == key)
            .and_then(|i| self.idle.remove(i));
        if let Some(p) = self.pipeline.take() {
            self.idle.push_back((self.active, p));
        }
        self.active = key;
        let reused = hit.is_some() && key.is_some();
        self.pipeline = hit.map(|(_, p)| p);
        if self.pipeline.is_none()
            && (self.idle.len() > 7 || self.idle_bytes() > self.budget.unwrap_or(16 * 1024 * 1024))
        {
            self.pipeline = self.idle.pop_front().map(|(_, p)| p);
        }
        self.trim();
        reused
    }
    pub fn push(&mut self, instance: Instance) {
        self.data.push(instance)
    }
    pub fn clear(&mut self) {
        self.data.clear();
    }
    pub fn len(&self) -> usize {
        self.data.len()
    }
    pub fn draw(
        &mut self,
        device: &Device,
        queue: &Queue,
        target: &Texture,
        scissor: [u32; 4],
        offset: [f32; 2],
        (reuse, clear): (bool, bool),
    ) -> (usize, wgpu::CommandBuffer) {
        let n = if reuse {
            self.pipeline.as_ref().unwrap().uploaded.len()
        } else {
            self.data.len()
        };
        if self
            .pipeline
            .as_ref()
            .is_none_or(|p| p.format != target.format())
        {
            let format = target.format();
            let program = match &self.program {
                Some((known, program)) if *known == format => program.clone(),
                _ => {
                    let program = Pipeline::program(device, format);
                    self.program = Some((format, program.clone()));
                    program
                }
            };
            self.pipeline = Some(Pipeline::new(device, format, n, program));
        }
        let p = self.pipeline.as_mut().unwrap();
        if p.buffer.size() < n as u64 * STRIDE {
            p.buffer = Pipeline::buffer(device, n);
            p.uploaded.clear();
            p.bundle = None;
        }
        if p.offset != offset {
            queue.write_buffer(&p.uniform, 0, offset.map(f32::to_ne_bytes).as_flattened());
            p.offset = offset;
        }
        let dirty = if reuse {
            0..0
        } else {
            changed_range(&p.uploaded, &self.data)
        };
        let uploaded = dirty.len();
        if !dirty.is_empty() {
            queue.write_buffer(
                &p.buffer,
                dirty.start as u64 * STRIDE,
                self.data[dirty].as_flattened().as_flattened(),
            );
        }
        // A retained run uses the same buffer and pipeline even when its
        // parent moves. Record once per instance count, never per frame.
        if reuse && p.bundle.as_ref().is_none_or(|(count, _)| *count != n) {
            let mut b = device.create_render_bundle_encoder(&wgpu::RenderBundleEncoderDescriptor {
                label: Some("Canto retained run"),
                color_formats: &[Some(p.format)],
                depth_stencil: None,
                sample_count: 1,
                multiview: None,
            });
            b.set_pipeline(&p.pipeline);
            b.set_bind_group(0, &p.group, &[]);
            b.set_vertex_buffer(0, p.buffer.slice(..));
            b.draw(0..4, 0..n as u32);
            p.bundle = Some((n, b.finish(&Default::default())));
        }
        let mut encoder = device.create_command_encoder(&Default::default());
        {
            let mut pass = encoder.begin_render_pass(&wgpu::RenderPassDescriptor {
                label: Some("Canto box batch"),
                #[cfg(feature = "profiling")]
                timestamp_writes: self.timestamps.as_ref().map(|(query_set, _)| {
                    wgpu::RenderPassTimestampWrites {
                        query_set,
                        beginning_of_pass_write_index: Some(0),
                        end_of_pass_write_index: Some(1),
                    }
                }),
                color_attachments: &[Some(wgpu::RenderPassColorAttachment {
                    view: &target.create_view(&Default::default()),
                    depth_slice: None,
                    resolve_target: None,
                    ops: wgpu::Operations {
                        load: if clear {
                            wgpu::LoadOp::Clear(wgpu::Color::BLACK)
                        } else {
                            wgpu::LoadOp::Load
                        },
                        store: wgpu::StoreOp::Store,
                    },
                })],
                ..Default::default()
            });
            let [x, y, w, h] = scissor;
            pass.set_scissor_rect(x, y, w, h);
            if reuse && let Some((_, bundle)) = &p.bundle {
                pass.execute_bundles(std::iter::once(bundle));
            } else {
                pass.set_pipeline(&p.pipeline);
                pass.set_bind_group(0, &p.group, &[]);
                pass.set_vertex_buffer(0, p.buffer.slice(..));
                pass.draw(0..4, 0..n as u32);
            }
        }

        #[cfg(feature = "profiling")]
        if let Some((q, resolve)) = self.timestamps.take() {
            encoder.resolve_query_set(&q, 0..2, &resolve, 0);
        }
        if !reuse {
            std::mem::swap(&mut p.uploaded, &mut self.data);
        }
        self.data.clear();
        (uploaded, encoder.finish())
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn uploads_only_a_changed_span() {
        let a = [[0; 4]; WORDS];
        let b = [[1; 4]; WORDS];
        assert_eq!(changed_range(&[], &[a, b]), 0..2);
        assert_eq!(changed_range(&[a, b, a], &[a, b, a]), 3..3);
        assert_eq!(changed_range(&[a, b, a], &[a, a, a]), 1..2);
        assert_eq!(changed_range(&[a, b, a], &[a, b]), 2..2);
        assert_eq!(changed_range(&[a, b], &[a, b, a]), 2..3);
    }
}

#[cfg(test)]
mod gpu_tests {
    use super::*;
    use crate::{
        paint::{Canvas, Paint},
        snapshot::read_rgba,
        ui::Ui,
        window::Gpu,
    };
    use std::time::Duration;

    fn surface(gpu: &Gpu) -> Texture {
        gpu.device.create_texture(&wgpu::TextureDescriptor {
            label: Some("UI box regression"),
            size: wgpu::Extent3d {
                width: 512,
                height: 128,
                depth_or_array_layers: 1,
            },
            mip_level_count: 1,
            sample_count: 1,
            dimension: wgpu::TextureDimension::D2,
            format: TextureFormat::Rgba8Unorm,
            usage: wgpu::TextureUsages::RENDER_ATTACHMENT | wgpu::TextureUsages::COPY_SRC,
            view_formats: &[],
            texture_binding_view_dimension: None,
        })
    }
    fn pixel(data: &[u8], x: usize, y: usize) -> &[u8] {
        let i = 4 * (512 * y + x);
        &data[i..i + 4]
    }

    #[test]
    #[ignore = "requires a GPU"]
    fn reuse_uploads_and_limit_damage_on_a_persistent_target() {
        let (gpu, _) = Gpu::new(&wgpu::Instance::default(), None);
        let target = surface(&gpu);
        let mut canvas = Canvas::new(&gpu);
        let xml = format!("<Strip><Box id='a'/>{}</Strip>", "<Box/>".repeat(15));
        let mut ui=Ui::parse(&xml,"Strip{flex-direction:row} Box{width:16px;height:16px;background:#ff0000;border:2px solid #0000ff;border-radius:5px} Box:checked{background:#00ff00}").unwrap();
        ui.layout(256., 64.);
        let draw = |c: &mut Canvas, ui: &mut Ui| ui.draw_at(c, Duration::ZERO, |_, _| {});
        canvas.frame(&gpu, &target, 2., |c, _| draw(c, &mut ui));
        assert_eq!(canvas.batch_stats().instances, 16);
        assert_eq!(canvas.batch_stats().uploaded_instances, 16);
        let first = read_rgba(&gpu, &target).unwrap();
        assert_eq!(pixel(&first, 16, 16), [255, 0, 0, 255]);
        assert_eq!(pixel(&first, 1, 16), [0, 0, 255, 255]);
        assert_eq!(pixel(&first, 0, 0), [0, 0, 0, 255]);
        canvas.frame(&gpu, &target, 2., |c, _| draw(c, &mut ui));
        assert_eq!(canvas.batch_stats().uploaded_instances, 0);
        ui.get_mut("a").unwrap().checked = true;
        canvas.frame_region(&gpu, &target, 2., Rect::new(0., 0., 8., 16.), |c, _| {
            draw(c, &mut ui)
        });
        assert_eq!(canvas.batch_stats().uploaded_instances, 1);
        let partial = read_rgba(&gpu, &target).unwrap();
        assert_eq!(pixel(&partial, 12, 16), [0, 255, 0, 255]);
        assert_eq!(pixel(&partial, 18, 16), [255, 0, 0, 255]);
        assert_eq!(pixel(&partial, 48, 16), [255, 0, 0, 255]);
        canvas.frame(&gpu, &target, 2., |c, _| draw(c, &mut ui));
        let full = read_rgba(&gpu, &target).unwrap();
        assert_eq!(pixel(&full, 18, 16), [0, 255, 0, 255]);
    }

    #[test]
    #[ignore = "requires a GPU"]
    fn retained_parent_moves_without_rebuilding_children() {
        let (gpu, _) = Gpu::new(&wgpu::Instance::default(), None);
        let target = surface(&gpu);
        let mut canvas = Canvas::new(&gpu);
        let mut ui = Ui::parse(
            &format!("<Window><Row>{}</Row></Window>", "<Box/>".repeat(16)),
            "Row{height:16px;flex-direction:row;animation:slide 1s linear forwards}
             Box{width:16px;height:16px;background:red}
             @keyframes slide{from{transform:none} to{transform:translateY(30px)}}",
        )
        .unwrap();
        ui.layout(256., 64.);
        for i in 0..2 {
            canvas.frame(&gpu, &target, 2., |c, _| {
                ui.draw_at(c, Duration::from_secs(i), |_, _| {})
            });
        }
        assert_eq!(canvas.batch_stats().reused, 16);
        assert_eq!(canvas.batch_stats().uploaded_instances, 0);
        assert_eq!(ui.scene_stats().sampled, 1);
        assert_eq!(ui.scene_stats().transforms, 1);
        assert_eq!(ui.inspect_at(4., 36.), Some(2));
        let moved = read_rgba(&gpu, &target).unwrap();
        assert_eq!(pixel(&moved, 8, 72), [255, 0, 0, 255]);
        assert_eq!(pixel(&moved, 8, 12), [0, 0, 0, 255]);
    }
    #[test]
    #[ignore = "requires a GPU"]
    fn static_and_dynamic_runs_reuse_separate_buffers() {
        let (gpu, _) = Gpu::new(&wgpu::Instance::default(), None);
        let target = surface(&gpu);
        let mut canvas = Canvas::new(&gpu);
        let row = "<Box/>".repeat(16);
        let mut ui=Ui::parse(&format!("<Window><Strip>{row}</Strip><Strip class='dynamic'>{row}</Strip></Window>"),
            "Strip{flex-direction:row;height:16px} Box{width:16px;height:16px;background:red} .dynamic Box{background:blue} .dynamic Box:hover{background:white}").unwrap();
        ui.layout(256., 64.);
        for _ in 0..2 {
            canvas.frame(&gpu, &target, 2., |c, _| {
                ui.draw_at(c, Duration::ZERO, |_, _| {})
            });
        }
        let stats = canvas.batch_stats();
        assert_eq!(
            (stats.draws, stats.reused, stats.uploaded_instances),
            (2, 16, 0)
        );
        let pixels = read_rgba(&gpu, &target).unwrap();
        assert_eq!(pixel(&pixels, 8, 12), [255, 0, 0, 255]);
        assert_eq!(pixel(&pixels, 8, 48), [0, 0, 255, 255]);
    }
    #[test]
    #[ignore = "requires a GPU"]
    fn mixed_order_transform_and_vector_fallback() {
        let (gpu, _) = Gpu::new(&wgpu::Instance::default(), None);
        let target = surface(&gpu);
        let mut canvas = Canvas::new(&gpu);
        let xml = format!(
            "<Window><Strip>{}</Strip><Canvas/><Strip class='overlay'>{}</Strip></Window>",
            "<Box/>".repeat(16),
            "<Box/>".repeat(16)
        );
        let css="Strip{flex-direction:row;height:16px} Box{width:16px;height:16px;background:#ff0000}
            Canvas{height:8px} .overlay{transform:translateY(-12px)} .overlay Box{background:#0000ff80}";
        let mut ui = Ui::parse(&xml, css).unwrap();
        ui.layout(256., 64.);
        let draw = |c: &mut Canvas, ui: &mut Ui| {
            ui.draw_at(c, Duration::ZERO, |c, _| {
                c.rect(
                    Rect::new(0., 8., 256., 12.),
                    0.,
                    &Paint::color(Color::hex("00ff00")),
                );
            })
        };
        canvas.frame(&gpu, &target, 2., |c, _| draw(c, &mut ui));
        assert_eq!(canvas.batch_stats().draws, 2);
        let batched = read_rgba(&gpu, &target).unwrap();
        canvas.frame(&gpu, &target, 2., |c, _| draw(c, &mut ui));
        assert_eq!(canvas.batch_stats().reused, 32);
        assert_eq!(canvas.batch_stats().uploaded_instances, 0);
        assert_eq!(read_rgba(&gpu, &target).unwrap(), batched);
        let bytes = canvas.instance_buffer_bytes();
        canvas.set_batch_cache_budget(0);
        assert!(canvas.instance_buffer_bytes() < bytes);
        canvas.frame(&gpu, &target, 2., |c, _| draw(c, &mut ui));
        assert_eq!(canvas.batch_stats().reused, 0);
        assert_eq!(read_rgba(&gpu, &target).unwrap(), batched);
        assert_eq!(pixel(&batched, 10, 10), [255, 0, 0, 255]);
        assert_eq!(pixel(&batched, 10, 20), [0, 255, 0, 255]);
        assert_eq!(pixel(&batched, 10, 30), [0, 127, 128, 255]);
        assert_eq!(pixel(&batched, 10, 46), [0, 0, 128, 255]);
        canvas.set_batching(false);
        canvas.frame(&gpu, &target, 2., |c, _| draw(c, &mut ui));
        assert_eq!(canvas.batch_stats().instances, 0);
        let reference = read_rgba(&gpu, &target).unwrap();
        for y in [10, 20, 30, 46] {
            assert_eq!(pixel(&batched, 10, y), pixel(&reference, 10, y));
        }
        canvas.set_batching(true);
        for style in [
            "Window{overflow:hidden}",
            "Window{opacity:0.6}",
            "Box{border:1px dashed #000000}",
            "Box{transform:scaleX(0.8)}",
        ] {
            let mut fallback = Ui::parse(&xml, &format!("{css} {style}")).unwrap();
            fallback.layout(256., 64.);
            canvas.frame(&gpu, &target, 2., |c, _| draw(c, &mut fallback));
            assert_eq!(canvas.batch_stats().instances, 0, "{style}");
        }
    }
}

#[test]
#[ignore = "requires a GPU"]
fn overlay_preserves_host_pixels_and_handles_scaled_input() {
    use crate::{
        paint::{Canvas, Color, Paint, Rect},
        snapshot::read_rgba,
        ui::{Action, Pointer, Ui},
        window::Gpu,
    };
    let (gpu, _) = Gpu::new(&wgpu::Instance::default(), None);
    let target = gpu.device.create_texture(&wgpu::TextureDescriptor {
        label: Some("host scene"),
        size: wgpu::Extent3d {
            width: 128,
            height: 64,
            depth_or_array_layers: 1,
        },
        mip_level_count: 1,
        sample_count: 1,
        dimension: wgpu::TextureDimension::D2,
        format: wgpu::TextureFormat::Rgba8Unorm,
        usage: wgpu::TextureUsages::RENDER_ATTACHMENT | wgpu::TextureUsages::COPY_SRC,
        view_formats: &[],
        texture_binding_view_dimension: None,
    });
    let mut canvas = Canvas::from_wgpu(&gpu.device, &gpu.queue);
    let mut ui = Ui::parse(
        &format!("<Hud><Button id='fire'/>{}</Hud>", "<Box/>".repeat(15)),
        "Hud{flex-direction:row} Button,Box{width:3px;height:12px;background:red}",
    )
    .unwrap();
    ui.try_layout(64., 32.).unwrap();
    ui.pointer(1., 4., Pointer::Down);
    assert_eq!(
        ui.pointer(1., 4., Pointer::Up),
        Some(Action::Click("fire".into()))
    );
    for scale in [0., -1., f32::NAN, f32::INFINITY] {
        assert!(canvas.overlay(&target, scale, |_, _| panic!()).is_err());
    }
    for batch in [true, false] {
        canvas.set_batching(batch);
        canvas.frame(&gpu, &target, 1., |c, r| {
            c.rect(r, 0., &Paint::color(Color::rgb(12, 34, 56)))
        });
        canvas
            .overlay(&target, 2., |c, r| {
                assert_eq!([r.w, r.h], [64., 32.]);
                ui.draw_at(c, std::time::Duration::ZERO, |_, _| {});
                c.rect(
                    Rect::new(4., 16., 6., 6.),
                    0.,
                    &Paint::color(Color::rgb(0, 255, 0)),
                );
            })
            .unwrap();
        assert_eq!(canvas.batch_stats().instances > 0, batch);
        let pixels = read_rgba(&gpu, &target).unwrap();
        let pixel = |x: usize, y: usize| {
            let i = (y * 128 + x) * 4;
            &pixels[i..i + 4]
        };
        assert_eq!(pixel(2, 8), [255, 0, 0, 255]);
        assert_eq!(pixel(12, 38), [0, 255, 0, 255]);
        assert_eq!(pixel(112, 40), [12, 34, 56, 255]);
    }
}
