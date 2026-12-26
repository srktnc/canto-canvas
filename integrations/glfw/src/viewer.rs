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
    pub click: Option<Vec2>,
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
            size: 80,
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
            click: None,
            previous: Instant::now(),
        }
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
        if playing {
            self.yaw += now.duration_since(self.previous).as_secs_f32() * 0.5;
        }
        self.previous = now;
        let eye = Mat4::from_rotation_y(self.yaw) * Mat4::from_rotation_x(-self.pitch);
        let view = glam::camera::rh::view::look_at_mat4(
            eye.transform_vector3(Vec3::Z) * self.distance,
            Vec3::ZERO,
            Vec3::Y,
        );
        let matrix = glam::camera::rh::proj::directx::perspective(
            0.8,
            target.width() as f32 / target.height() as f32,
            0.05,
            40.,
        ) * view;
        if let Some(point) = self.click.take() {
            self.selected = pick(&self.faces, matrix, point);
        }
        queue.write_buffer(
            &self.uniforms,
            0,
            bytemuck::cast_slice(&matrix.to_cols_array()),
        );
        queue.write_buffer(
            &self.uniforms,
            64,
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
