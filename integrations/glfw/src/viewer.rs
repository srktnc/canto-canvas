use crate::model::{Triangle, pick};
use glam::{Mat4, Vec2, Vec3};
use std::time::Instant;
use wgpu::{util::DeviceExt, *};

pub struct Viewer {
    faces: Vec<Triangle>,
    vertices: Buffer,
    uniforms: Buffer,
    group: BindGroup,
    pipeline: RenderPipeline,
    depth: Option<Texture>,
    pub yaw: f32,
    pub pitch: f32,
    pub distance: f32,
    selected: Option<usize>,
    pub camera: Mat4,
    pub gizmo: crate::gizmo::Gizmo,
    previous: Instant,
}
impl Viewer {
    pub fn new(device: &Device, format: TextureFormat, faces: Vec<Triangle>) -> Self {
        let mut data = Vec::with_capacity(18 * faces.len());
        for &[a, b, c] in &faces {
            let normal = (b - a).cross(c - a).normalize_or_zero();
            for point in [a, b, c] {
                data.extend(point.to_array());
                data.extend(normal.to_array());
            }
        }
        let vertices = device.create_buffer_init(&util::BufferInitDescriptor {
            label: Some("mesh"),
            contents: bytemuck::cast_slice(&data),
            usage: BufferUsages::VERTEX,
        });
        let uniforms = device.create_buffer(&BufferDescriptor {
            label: None,
            size: 144,
            usage: BufferUsages::UNIFORM | BufferUsages::COPY_DST,
            mapped_at_creation: false,
        });
        let module = device.create_shader_module(include_wgsl!("mesh.wgsl"));
        let pipeline = device.create_render_pipeline(&RenderPipelineDescriptor {
            label: Some("glTF"),
            layout: None,
            vertex: VertexState {
                module: &module,
                entry_point: Some("project"),
                buffers: &[Some(VertexBufferLayout {
                    array_stride: 24,
                    step_mode: VertexStepMode::Vertex,
                    attributes: &vertex_attr_array![0=>Float32x3,1=>Float32x3],
                })],
                compilation_options: Default::default(),
            },
            fragment: Some(FragmentState {
                module: &module,
                entry_point: Some("shade"),
                targets: &[Some(format.into())],
                compilation_options: Default::default(),
            }),
            depth_stencil: Some(DepthStencilState {
                format: TextureFormat::Depth32Float,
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
        let group = device.create_bind_group(&BindGroupDescriptor {
            label: None,
            layout: &pipeline.get_bind_group_layout(0),
            entries: &[BindGroupEntry {
                binding: 0,
                resource: uniforms.as_entire_binding(),
            }],
        });
        Self {
            faces,
            vertices,
            uniforms,
            group,
            pipeline,
            depth: None,
            yaw: 0.4,
            pitch: 0.25,
            distance: 3.,
            selected: None,
            camera: Mat4::IDENTITY,
            gizmo: Default::default(),
            previous: Instant::now(),
        }
    }
    pub fn press(&mut self, point: Vec2, size: Vec2) {
        if !self
            .gizmo
            .press(point, size, self.camera, self.selected.is_some())
        {
            let ndc = point / size * Vec2::new(2., -2.) + Vec2::new(-1., 1.);
            self.selected = pick(&self.faces, self.camera * self.gizmo.pose.matrix(), ndc);
        }
    }
    pub fn controls(&self, c: &mut canto_host::paint::Canvas, r: canto_host::paint::Rect) {
        self.gizmo.paint(c, r, self.camera, self.selected.is_some())
    }
    pub fn draw(
        &mut self,
        device: &Device,
        queue: &Queue,
        encoder: &mut CommandEncoder,
        target: &Texture,
        playing: bool,
    ) {
        let now = Instant::now();
        if playing && !self.gizmo.active() {
            self.yaw += now.duration_since(self.previous).as_secs_f32() * 0.5;
        }
        self.previous = now;
        let eye = Mat4::from_rotation_y(self.yaw) * Mat4::from_rotation_x(-self.pitch);
        let view = glam::camera::rh::view::look_at_mat4(
            eye.transform_vector3(Vec3::Z) * self.distance,
            Vec3::ZERO,
            Vec3::Y,
        );
        self.camera = glam::camera::rh::proj::directx::perspective(
            0.8,
            target.width() as f32 / target.height() as f32,
            0.05,
            40.,
        ) * view;
        let model = self.gizmo.pose.matrix();
        let matrix = self.camera * model;
        queue.write_buffer(
            &self.uniforms,
            64,
            bytemuck::cast_slice(&model.inverse().transpose().to_cols_array()),
        );
        queue.write_buffer(
            &self.uniforms,
            0,
            bytemuck::cast_slice(&matrix.to_cols_array()),
        );
        queue.write_buffer(
            &self.uniforms,
            128,
            &self.selected.map_or(u32::MAX, |x| x as u32).to_ne_bytes(),
        );
        if self
            .depth
            .as_ref()
            .is_none_or(|depth| depth.size() != target.size())
        {
            self.depth = Some(device.create_texture(&TextureDescriptor {
                label: Some("viewport depth"),
                size: target.size(),
                mip_level_count: 1,
                sample_count: 1,
                dimension: TextureDimension::D2,
                format: TextureFormat::Depth32Float,
                usage: TextureUsages::RENDER_ATTACHMENT,
                view_formats: &[],
                texture_binding_view_dimension: None,
            }));
        }
        let mut pass = encoder.begin_render_pass(&RenderPassDescriptor {
            color_attachments: &[Some(RenderPassColorAttachment {
                view: &target.create_view(&Default::default()),
                depth_slice: None,
                resolve_target: None,
                ops: Operations {
                    load: LoadOp::Load,
                    store: StoreOp::Store,
                },
            })],
            depth_stencil_attachment: Some(RenderPassDepthStencilAttachment {
                view: &self
                    .depth
                    .as_ref()
                    .unwrap()
                    .create_view(&Default::default()),
                depth_ops: Some(Operations {
                    load: LoadOp::Clear(1.),
                    store: StoreOp::Discard,
                }),
                stencil_ops: None,
            }),
            ..Default::default()
        });
        pass.set_pipeline(&self.pipeline);
        pass.set_bind_group(0, &self.group, &[]);
        pass.set_vertex_buffer(0, self.vertices.slice(..));
        pass.draw(0..self.faces.len() as u32 * 3, 0..1);
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use canto_canvas::{
        paint::Canvas,
        window::{Gpu, Scene},
    };
    struct Preview {
        viewer: Viewer,
        canvas: Canvas,
    }
    impl Scene for Preview {
        fn render(&mut self, g: &Gpu, target: &Texture, scale: f32) {
            self.canvas.frame(g, target, scale, |c, r| {
                use canto_canvas::paint::{Color, Paint};
                c.rect(r, 0., &Paint::color(Color::rgb(10, 20, 36)));
            });
            let mut encoder = g.device.create_command_encoder(&Default::default());
            self.viewer
                .draw(&g.device, &g.queue, &mut encoder, target, false);
            g.queue.submit([encoder.finish()]);
            let size = Vec2::new(target.width() as f32, target.height() as f32) / scale;
            self.viewer.press(size * 0.5, size);
            assert!(self.viewer.selected.is_some());
            let mut encoder = g.device.create_command_encoder(&Default::default());
            self.viewer
                .draw(&g.device, &g.queue, &mut encoder, target, false);
            g.queue.submit([encoder.finish()]);
            self.canvas
                .overlay(target, scale, |c, r| self.viewer.controls(c, r))
                .unwrap();
        }
    }
    #[test]
    #[ignore = "requires a GPU"]
    fn selected_mesh_preview() {
        let faces = crate::model::load(std::path::Path::new("tetrahedron.gltf")).unwrap();
        let output = std::env::var_os("CANTO_PREVIEW").map(std::path::PathBuf::from);
        let file = output.clone().unwrap_or_else(|| {
            std::env::temp_dir().join(format!("canto-preview-{}.png", std::process::id()))
        });
        canto_canvas::snapshot(&file, 960, 540, 1., |g| Preview {
            viewer: Viewer::new(&g.device, TextureFormat::Rgba8Unorm, faces),
            canvas: Canvas::new(g),
        })
        .unwrap();
        if output.is_none() {
            std::fs::remove_file(file).unwrap();
        }
    }
}

#[test]
#[ignore = "release benchmark on a GPU"]
fn viewport_frames() {
    use canto_canvas::{paint::Canvas, shader::Viewport3D, window::Gpu};
    let (g, _) = Gpu::new(&Instance::default(), None);
    let mut c = Canvas::new(&g);
    let target = Viewport3D::new(&g, &mut c, "bench", [960, 540]).unwrap();
    let mut viewer = Viewer::new(
        &g.device,
        Viewport3D::FORMAT,
        crate::model::load(std::path::Path::new("assembly.gltf")).unwrap(),
    );
    for orbit in [false, true] {
        let mut cpu = Vec::new();
        let mut total = Vec::new();
        for i in 0..140 {
            if orbit {
                viewer.yaw = i as f32 * 0.01;
            }
            let start = Instant::now();
            let mut encoder = g.device.create_command_encoder(&Default::default());
            viewer.draw(&g.device, &g.queue, &mut encoder, target.texture(), false);
            g.queue.submit([encoder.finish()]);
            let encoded = start.elapsed();
            g.device.poll(PollType::wait_indefinitely()).unwrap();
            if i >= 20 {
                total.push(start.elapsed().as_secs_f64() * 1e6);
                cpu.push(encoded.as_secs_f64() * 1e6);
            }
            if i == 19
                && let Some(prefix) = std::env::var_os("VIEW_CAPTURE")
            {
                std::fs::write(
                    format!("{}-{orbit}.rgba", prefix.to_string_lossy()),
                    target.read_rgba(&g).unwrap(),
                )
                .unwrap();
            }
        }
        cpu.sort_by(f64::total_cmp);
        total.sort_by(f64::total_cmp);
        println!(
            "frames,{orbit},{:.3},{:.3},{:.3}",
            cpu[59], total[59], total[113]
        );
    }
}
