mod coverage;
use crate::{
    gizmo::{Gizmo, Pose},
    model::Scene as Model,
};
use glam::{Mat4, Vec2, Vec3};
use std::time::Instant;
use wgpu::{util::DeviceExt, *};

pub struct Viewer {
    model: Model,
    edits: Vec<Gizmo>,
    transforms: Vec<Mat4>,
    active: usize,
    show_handles: bool,
    records: Vec<[u32; 56]>,
    pub pbr: bool,
    vertices: Buffer,
    materials: Option<crate::material::GpuMaterials>,
    node_buffer: Buffer,
    palette: Option<Buffer>,
    morph_targets: Option<Buffer>,
    group: BindGroup,
    pipeline: RenderPipeline,
    blend: Option<(RenderPipeline, BindGroup)>,
    coverage: Option<coverage::Coverage>,
    depth: Option<Texture>,
    pub yaw: f32,
    pub pitch: f32,
    pub distance: f32,
    selected: Option<usize>,
    pub camera: Mat4,

    previous: Instant,
}
impl Viewer {
    pub fn new(device: &Device, queue: &Queue, format: TextureFormat, mut model: Model) -> Self {
        let count = model.nodes.len();
        let indices = model
            .rig
            .as_mut()
            .map(|r| std::mem::take(&mut r.morph.indices))
            .unwrap_or_default();
        let words = if indices.is_empty() { 7 } else { 8 };
        let mut data = Vec::with_capacity(3 * words * model.faces.len());
        for (id, node) in model.nodes.iter().enumerate() {
            for &[a, b, c] in &model.faces[node.faces.clone()] {
                let normal = (b - a).cross(c - a).normalize_or_zero();
                for point in [a, b, c] {
                    let vertex = data.len() / words;
                    let normal = model
                        .normals
                        .get(vertex)
                        .copied()
                        .filter(|v| v.length_squared() > 0.)
                        .unwrap_or(normal);
                    data.extend(point.to_array().map(f32::to_bits));
                    data.extend(normal.to_array().map(f32::to_bits));
                    data.push(id as u32);
                    if !indices.is_empty() {
                        data.push(indices.get(vertex).copied().unwrap_or_default());
                    }
                }
            }
        }
        model.normals = Vec::new();
        let vertices = device.create_buffer_init(&util::BufferInitDescriptor {
            label: Some("mesh"),
            contents: bytemuck::cast_slice(&data),
            usage: BufferUsages::VERTEX,
        });
        let node_buffer = device.create_buffer(&BufferDescriptor {
            label: None,
            size: 224 * count as u64,
            usage: BufferUsages::STORAGE | BufferUsages::COPY_DST,
            mapped_at_creation: false,
        });
        let module = device.create_shader_module(include_wgsl!("mesh.wgsl"));
        let materials = std::mem::take(&mut model.materials);
        let skin = model
            .rig
            .as_mut()
            .filter(|r| !r.palette.is_empty())
            .map(|rig| {
                let vertices = device.create_buffer_init(&util::BufferInitDescriptor {
                    label: Some("joint indices and weights"),
                    contents: bytemuck::cast_slice(rig.influences.as_flattened()),
                    usage: BufferUsages::STORAGE,
                });
                rig.influences = Vec::new();
                let palette = device.create_buffer(&BufferDescriptor {
                    label: Some("joint palette"),
                    size: 64 * rig.palette.len() as u64,
                    usage: BufferUsages::STORAGE | BufferUsages::COPY_DST,
                    mapped_at_creation: false,
                });
                (vertices, palette)
            });
        let morph = model
            .rig
            .as_mut()
            .filter(|r| !r.morph.targets.is_empty())
            .map(|r| {
                let deltas = device.create_buffer_init(&util::BufferInitDescriptor {
                    label: Some("glTF morph deltas"),
                    contents: bytemuck::cast_slice(r.morph.deltas.as_flattened()),
                    usage: BufferUsages::STORAGE,
                });
                r.morph.deltas = Vec::new();
                let targets = device.create_buffer_init(&util::BufferInitDescriptor {
                    label: Some("glTF target weights"),
                    contents: bytemuck::cast_slice(r.morph.targets.as_flattened()),
                    usage: BufferUsages::STORAGE | BufferUsages::COPY_DST,
                });
                (deltas, targets)
            });
        let shaded = materials.enabled() || skin.is_some() || morph.is_some();
        let attributes = vertex_attr_array![0=>Float32x3,1=>Float32x3,2=>Uint32,7=>Uint32];
        let buffers = [
            Some(VertexBufferLayout {
                array_stride: words as u64 * 4,
                step_mode: VertexStepMode::Vertex,
                attributes: if morph.is_some() {
                    &attributes
                } else {
                    &attributes[..3]
                },
            }),
            Some(VertexBufferLayout {
                array_stride: 40,
                step_mode: VertexStepMode::Vertex,
                attributes: &vertex_attr_array![3=>Float32x2,4=>Float32x2,5=>Float32x2,6=>Float32x4],
            }),
        ];
        let alpha = materials.alpha() || skin.is_some() || morph.is_some();
        let make_pipeline = |transparent: bool| {
            let targets = [
                Some(ColorTargetState {
                    format,
                    blend: transparent.then_some(BlendState::ALPHA_BLENDING),
                    write_mask: ColorWrites::ALL,
                }),
                Some(TextureFormat::R32Uint.into()),
            ];
            let pipeline = device.create_render_pipeline(&RenderPipelineDescriptor {
                label: Some("glTF"),
                layout: None,
                vertex: VertexState {
                    module: &module,
                    entry_point: Some(if morph.is_some() && skin.is_some() {
                        "morph_skin_project"
                    } else if morph.is_some() {
                        "morph_project"
                    } else if skin.is_some() {
                        "skin_project"
                    } else if shaded {
                        "material_project"
                    } else {
                        "project"
                    }),
                    buffers: if shaded { &buffers } else { &buffers[..1] },
                    compilation_options: Default::default(),
                },
                fragment: Some(FragmentState {
                    module: &module,
                    entry_point: Some(if alpha {
                        "coverage"
                    } else if shaded {
                        "material_shade"
                    } else {
                        "shade"
                    }),
                    targets: if alpha { &targets } else { &targets[..1] },
                    compilation_options: Default::default(),
                }),
                depth_stencil: Some(DepthStencilState {
                    format: TextureFormat::Depth32Float,
                    depth_write_enabled: Some(!transparent),
                    depth_compare: Some(CompareFunction::Less),
                    stencil: Default::default(),
                    bias: Default::default(),
                }),
                primitive: Default::default(),
                multisample: Default::default(),
                multiview_mask: None,
                cache: None,
            });
            let mut bindings = vec![BindGroupEntry {
                binding: 0,
                resource: node_buffer.as_entire_binding(),
            }];
            if let Some((vertices, palette)) = &skin {
                bindings.push(BindGroupEntry {
                    binding: 1,
                    resource: vertices.as_entire_binding(),
                });
                bindings.push(BindGroupEntry {
                    binding: 2,
                    resource: palette.as_entire_binding(),
                });
            }
            if let Some((deltas, targets)) = &morph {
                bindings.push(BindGroupEntry {
                    binding: 3,
                    resource: deltas.as_entire_binding(),
                });
                bindings.push(BindGroupEntry {
                    binding: 4,
                    resource: targets.as_entire_binding(),
                });
            }
            let group = device.create_bind_group(&BindGroupDescriptor {
                label: None,
                layout: &pipeline.get_bind_group_layout(0),
                entries: &bindings,
            });
            (pipeline, group)
        };
        let (pipeline, group) = make_pipeline(false);
        let blend = materials.blends().then(|| make_pipeline(true));
        Self {
            pbr: materials.pbr(),
            materials: shaded.then(|| {
                materials.upload(
                    device,
                    queue,
                    &pipeline,
                    blend.as_ref().map(|b| &b.0),
                    &model,
                )
            }),
            blend,
            coverage: alpha.then(|| coverage::Coverage::new(device, queue)),
            model,
            active: 0,
            show_handles: false,
            edits: (0..count).map(|_| Gizmo::default()).collect(),
            transforms: vec![Mat4::IDENTITY; count],
            records: vec![[0; 56]; count],
            vertices,
            node_buffer,
            palette: skin.map(|(_, p)| p),
            morph_targets: morph.map(|(_, t)| t),
            group,
            pipeline,
            depth: None,
            yaw: 0.4,
            pitch: 0.25,
            distance: 3.,
            selected: None,
            camera: Mat4::IDENTITY,

            previous: Instant::now(),
        }
    }
    pub fn gizmo(&self) -> &Gizmo {
        &self.edits[self.active]
    }
    pub fn gizmo_mut(&mut self) -> &mut Gizmo {
        &mut self.edits[self.active]
    }
    fn parent_delta(&self, index: usize) -> Mat4 {
        self.model.nodes[index]
            .parent
            .map_or(Mat4::IDENTITY, |p| self.transforms[p])
    }
    pub fn seek_export(&mut self, time: f32) {
        if let Some(rig) = &mut self.model.rig {
            rig.seek(time);
        }
    }
    pub fn step_clip(&mut self, frames: i32) {
        if let Some(rig) = self.model.rig.as_mut()
            && let Some((_, time, _)) = rig.current()
        {
            rig.seek(time + frames as f32 / 60.);
        }
    }
    fn timeline(width: f32) -> canto_host::paint::Rect {
        canto_host::paint::Rect::new(width - 232., 64., 212., 40.)
    }
    pub fn next_clip(&mut self, playing: bool) {
        self.gizmo_mut().cancel();
        if let Some(rig) = &mut self.model.rig {
            rig.next(if playing { 0.35 } else { 0. });
        }
    }
    fn axes(&self) -> Mat4 {
        if let Some(rig) = &self.model.rig {
            return self.camera * rig.axes[self.active];
        }
        self.camera * self.parent_delta(self.active) * self.model.nodes[self.active].frame
    }
    fn select(&mut self, index: usize, face: Option<usize>) {
        let mode = self.gizmo().mode;
        self.gizmo_mut().cancel();
        self.active = index;
        self.gizmo_mut().mode(mode);
        self.selected = face;
        self.show_handles = true;
    }
    pub fn cycle(&mut self, forward: bool) {
        let n = self.model.nodes.len();
        let index = if !self.show_handles {
            0
        } else if forward {
            (self.active + 1) % n
        } else {
            (self.active + n - 1) % n
        };
        self.select(index, self.model.nodes[index].faces.clone().next());
    }
    pub fn press(&mut self, point: Vec2, size: Vec2) {
        let bar = Self::timeline(size.x);
        if let Some(rig) = self.model.rig.as_mut()
            && let Some((_, _, duration)) = rig.current()
            && (bar.x..bar.x + bar.w).contains(&point.x)
            && (bar.y..bar.y + bar.h).contains(&point.y)
        {
            rig.seek((point.x - bar.x - 10.) / (bar.w - 20.) * duration);
            return;
        }
        let axes = self.axes();
        let visible = self.show_handles;
        if !self.gizmo_mut().press(point, size, axes, visible) {
            let ndc = point / size * Vec2::new(2., -2.) + Vec2::new(-1., 1.);
            let hit = if let Some(ids) = &self.coverage {
                ids.face(point / size).and_then(|face| {
                    let node = self.model.nodes.partition_point(|n| n.faces.end <= face);
                    (node < self.model.nodes.len()).then_some((node, face))
                })
            } else {
                self.model.pick(&self.transforms, self.camera, ndc)
            };
            if let Some((node, face)) = hit {
                self.select(node, Some(face));
            } else {
                self.selected = None;
                self.show_handles = false;
            }
        }
    }
    pub fn controls(&self, c: &mut canto_host::paint::Canvas, r: canto_host::paint::Rect) {
        use canto_host::paint::{Align, Color, Paint, Rect};
        self.gizmo().paint(c, r, self.axes(), self.show_handles);
        if self.materials.is_some() && r.w >= 700. {
            let area = Rect::new(20., r.h - 52., 120., 36.);
            c.rect(area, 8., &Paint::color(Color::hex("101b2ee0")));
            c.text(
                area,
                if self.pbr { "P   Studio" } else { "P   Simple" },
                c.font(Color::white(), 13., 550., false),
                Align::Center,
            );
        }
        if let Some((name, time, duration)) = self.model.rig.as_ref().and_then(|r| r.current()) {
            let area = Self::timeline(r.w);
            let name: String = name.chars().filter(|c| !c.is_control()).take(13).collect();
            c.rect(area, 8., &Paint::color(Color::hex("101b2ee0")));
            let track = Rect::new(area.x + 10., area.y + 30., area.w - 20., 3.);
            if let Some(t) = self.model.rig.as_ref().and_then(|r| r.blend_progress()) {
                c.rect(
                    Rect::new(area.x, area.y + area.h - 2., area.w * t, 2.),
                    1.,
                    &Paint::color(Color::hex("ffbc63")),
                );
            }
            let u = if duration > 0. { time / duration } else { 0. };
            c.rect(track, 1.5, &Paint::color(Color::hex("415368")));
            if u > 0. {
                c.rect(
                    Rect {
                        w: track.w * u,
                        ..track
                    },
                    1.5,
                    &Paint::color(Color::hex("64edb5")),
                );
            }
            c.dot(track.x + track.w * u, track.y + 1.5, 4., Color::white());
            c.text(
                Rect { h: 26., ..area },
                &format!("N   {name}   {time:.2}/{duration:.2}s"),
                c.font(Color::white(), 12., 540., false),
                Align::Center,
            );
        }
        let count = self.model.nodes.len();
        if count > 1 {
            let text = if self.show_handles {
                let node = &self.model.nodes[self.active];
                let name: String = node
                    .name
                    .chars()
                    .filter(|x| !x.is_control())
                    .take(25)
                    .collect();
                format!("[ / ]    {} of {count}    ·    {name}", self.active + 1)
            } else {
                format!("[ / ]    Browse {count} nodes")
            };
            let area = Rect::new((r.w - 356.) * 0.5, r.h - 91., 356., 32.);
            c.rect(area, 8., &Paint::color(Color::hex("101b2ee0")));
            c.text(
                area,
                &text,
                c.font(Color::white(), 13., 550., false),
                Align::Center,
            );
        }
    }
    fn update_nodes(&mut self, queue: &Queue, eye: Vec3) {
        if let Some(rig) = &mut self.model.rig
            && rig.evaluate(&self.model.nodes, &self.edits, &mut self.transforms)
            && let Some(buffer) = &self.palette
        {
            queue.write_buffer(buffer, 0, bytemuck::cast_slice(rig.palette.as_flattened()));
        }
        if let (Some(buffer), Some(rig)) = (&self.morph_targets, &mut self.model.rig) {
            let m = &mut rig.morph;
            let mut dirty = m.targets.len()..0;
            for (i, (t, w)) in m.targets.iter_mut().zip(&m.current).enumerate() {
                if t[1] != w.to_bits() {
                    t[1] = w.to_bits();
                    dirty.start = dirty.start.min(i);
                    dirty.end = i + 1;
                }
            }
            if !dirty.is_empty() {
                queue.write_buffer(
                    buffer,
                    dirty.start as u64 * 8,
                    bytemuck::cast_slice(m.targets[dirty].as_flattened()),
                );
            }
        }
        let mut dirty = self.records.len()..0;
        for (i, node) in self.model.nodes.iter().enumerate() {
            let transform = if self.model.rig.is_some() {
                self.transforms[i]
            } else {
                let parent = self.parent_delta(i);
                let pose = self.edits[i].pose;
                let transform = if pose == Pose::default() {
                    parent
                } else {
                    parent * node.frame * pose.matrix() * node.inverse
                };
                self.transforms[i] = transform;
                transform
            };
            if node.faces.is_empty() {
                continue;
            }
            let mut record = [0; 56];
            record[..16]
                .copy_from_slice(&(self.camera * transform).to_cols_array().map(f32::to_bits));
            let normal = if transform.determinant() == 0. {
                Mat4::IDENTITY
            } else {
                transform.inverse().transpose()
            };
            record[16..32].copy_from_slice(&normal.to_cols_array().map(f32::to_bits));
            record[32] = self
                .selected
                .filter(|face| node.faces.contains(face))
                .map_or(u32::MAX, |x| x as u32);
            record[33] = u32::from(self.pbr);
            if let Some(rig) = &self.model.rig {
                let targets = &rig.morph.ranges[i];
                record[34] = targets.start as u32;
                record[35] = targets.len() as u32;
            }
            record[36..52].copy_from_slice(&transform.to_cols_array().map(f32::to_bits));
            record[52..56].copy_from_slice(&eye.extend(1.).to_array().map(f32::to_bits));
            if self.records[i] != record {
                self.records[i] = record;
                dirty.start = dirty.start.min(i);
                dirty.end = i + 1;
            }
        }
        if !dirty.is_empty() {
            queue.write_buffer(
                &self.node_buffer,
                dirty.start as u64 * 224,
                bytemuck::cast_slice(self.records[dirty].as_flattened()),
            );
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
        if playing && !self.gizmo().active() {
            let dt = now.duration_since(self.previous).as_secs_f32();
            if let Some(rig) = &mut self.model.rig
                && rig.current().is_some()
            {
                rig.advance(dt);
            } else {
                self.yaw += dt * 0.5;
            }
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
        self.update_nodes(queue, eye.transform_vector3(Vec3::Z) * self.distance);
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
        let color = target.create_view(&Default::default());
        let ids = self.coverage.as_mut().map(|c| c.view(target.size()));
        let outputs = [
            Some(RenderPassColorAttachment {
                view: &color,
                depth_slice: None,
                resolve_target: None,
                ops: Operations {
                    load: LoadOp::Load,
                    store: StoreOp::Store,
                },
            }),
            ids.as_ref().map(|view| RenderPassColorAttachment {
                view,
                depth_slice: None,
                resolve_target: None,
                ops: Operations {
                    load: LoadOp::Clear(Color::TRANSPARENT),
                    store: StoreOp::Store,
                },
            }),
        ];
        let mut pass = encoder.begin_render_pass(&RenderPassDescriptor {
            color_attachments: if ids.is_some() {
                &outputs
            } else {
                &outputs[..1]
            },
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
        if let Some(materials) = &mut self.materials {
            materials.draw(
                &mut pass,
                self.blend.as_ref(),
                self.camera,
                &self.transforms,
            )
        } else {
            pass.draw(0..self.model.faces.len() as u32 * 3, 0..1);
        }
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
        select: bool,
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
            if !self.select {
                return;
            }
            let size = Vec2::new(target.width() as f32, target.height() as f32) / scale;
            let cursor = if self.viewer.model.nodes.len() > 1 {
                let triangle = self.viewer.model.faces[if self.viewer.materials.is_some() {
                    2
                } else {
                    0
                }];
                let center = triangle.into_iter().sum::<Vec3>() / 3.;
                let ndc = self.viewer.camera.project_point3(center).truncate();
                (ndc * Vec2::new(0.5, -0.5) + Vec2::splat(0.5)) * size
            } else {
                size * 0.5
            };
            self.viewer.press(cursor, size);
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
        preview("tetrahedron.gltf", "CANTO_PREVIEW")
    }
    #[test]
    #[ignore = "requires a GPU"]
    fn selected_assembly_preview() {
        preview("assembly.gltf", "CANTO_ASSEMBLY_PREVIEW")
    }
    #[test]
    #[ignore = "requires a GPU"]
    fn selected_material_preview() {
        preview("swatches.gltf", "CANTO_MATERIAL_PREVIEW")
    }
    #[test]
    #[ignore = "requires a GPU"]
    fn filtering_preview() {
        preview("filtering.gltf", "CANTO_FILTER_PREVIEW")
    }
    #[test]
    #[ignore = "requires a GPU"]
    fn transparency_preview() {
        preview("transparency.gltf", "CANTO_ALPHA_PREVIEW")
    }
    #[test]
    #[ignore = "requires a GPU"]
    fn finishes_preview() {
        preview("finishes.glb", "CANTO_FINISHES_PREVIEW")
    }
    #[test]
    #[ignore = "requires a GPU"]
    fn reed_preview() {
        preview("reed.glb", "CANTO_REED_PREVIEW")
    }
    #[test]
    #[ignore = "requires a GPU"]
    fn bloom_preview() {
        preview("bloom.glb", "CANTO_BLOOM_PREVIEW")
    }
    fn preview(name: &str, variable: &str) {
        let faces = crate::model::load(std::path::Path::new(name)).unwrap();
        let output = std::env::var_os(variable).map(std::path::PathBuf::from);
        let file = output.clone().unwrap_or_else(|| {
            std::env::temp_dir().join(format!("canto-preview-{name}-{}.png", std::process::id()))
        });
        canto_canvas::snapshot(&file, 960, 540, 1., |g| Preview {
            select: !matches!(
                name,
                "filtering.gltf" | "transparency.gltf" | "finishes.glb" | "reed.glb" | "bloom.glb"
            ),
            viewer: {
                let mut v = Viewer::new(&g.device, &g.queue, TextureFormat::Rgba8Unorm, faces);
                if name == "bloom.glb" {
                    v.model.rig.as_mut().unwrap().advance(0.72);
                    v.distance = 2.4;
                    v.pitch = 0.1;
                    v.yaw = 0.18;
                }
                if name == "reed.glb" {
                    v.model.rig.as_mut().unwrap().advance(1.);
                    v.distance = 2.65;
                    v.pitch = 0.;
                }
                if name == "finishes.glb" {
                    v.yaw = 0.;
                    v.pitch = 0.;
                    v.distance = 1.65;
                }
                v
            },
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
    let variant = std::env::var("VIEW_SWATCHES").ok();
    let path = if variant.as_deref() == Some("bloom") {
        "bloom.glb"
    } else if matches!(variant.as_deref(), Some("reed" | "playing" | "transition")) {
        "reed.glb"
    } else if variant.as_deref() == Some("finishes") {
        "finishes.glb"
    } else if variant.as_deref() == Some("alpha") {
        "transparency.gltf"
    } else if variant.as_deref() == Some("filtering") {
        "filtering.gltf"
    } else if variant.is_some() {
        "swatches.gltf"
    } else {
        "assembly.gltf"
    };
    let mut scene = crate::model::load(std::path::Path::new(path)).unwrap();
    if variant.as_deref() == Some("plain") {
        scene.materials = Default::default();
    }
    let begin = Instant::now();
    let mut viewer = Viewer::new(&g.device, &g.queue, Viewport3D::FORMAT, scene);
    if matches!(variant.as_deref(), Some("alpha" | "filtering")) {
        g.device.poll(PollType::wait_indefinitely()).unwrap();
        println!("setup,{:.3}", begin.elapsed().as_secs_f64() * 1e6);
    }
    for orbit in [false, true] {
        let mut cpu = Vec::new();
        let mut total = Vec::new();
        for i in 0..140 {
            if orbit {
                viewer.yaw = i as f32 * 0.01;
            }
            let start = Instant::now();
            let mut encoder = g.device.create_command_encoder(&Default::default());
            if variant.as_deref() == Some("transition") && i % 30 == 15 {
                viewer.next_clip(true);
            }
            if matches!(variant.as_deref(), Some("playing" | "transition" | "bloom")) {
                viewer.model.rig.as_mut().unwrap().advance(1. / 60.);
            }
            if matches!(
                variant.as_deref(),
                Some("alpha" | "finishes" | "reed" | "playing" | "transition" | "bloom")
            ) {
                encoder.begin_render_pass(&RenderPassDescriptor {
                    color_attachments: &[Some(RenderPassColorAttachment {
                        view: &target.texture().create_view(&Default::default()),
                        resolve_target: None,
                        depth_slice: None,
                        ops: Operations {
                            load: LoadOp::Clear(Color::BLACK),
                            store: StoreOp::Store,
                        },
                    })],
                    ..Default::default()
                });
            }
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

#[test]
#[ignore = "requires a GPU"]
fn hierarchy_moves_only_the_selected_instance_and_pick_follows_pixels() {
    use canto_canvas::{paint::Canvas, shader::Viewport3D, window::Gpu};
    let (g, _) = Gpu::new(&Instance::default(), None);
    let mut canvas = Canvas::new(&g);
    let target = Viewport3D::new(&g, &mut canvas, "nodes", [960, 540]).unwrap();
    let scene = crate::model::load(std::path::Path::new("assembly.gltf")).unwrap();
    assert_eq!(scene.nodes.len(), 3);
    assert_eq!(scene.nodes[1].faces, 0..4);
    assert_eq!(scene.nodes[2].faces, 4..8);
    assert_eq!(scene.nodes[2].parent, Some(0));
    let mut viewer = Viewer::new(&g.device, &g.queue, Viewport3D::FORMAT, scene);
    viewer.pitch = 0.;
    viewer.yaw = 0.;
    let mut render = |v: &mut Viewer| {
        canvas.frame(&g, target.texture(), 1., |_, _| {});
        let mut encoder = g.device.create_command_encoder(&Default::default());
        v.draw(&g.device, &g.queue, &mut encoder, target.texture(), false);
        g.queue.submit([encoder.finish()]);
        target.read_rgba(&g).unwrap()
    };
    let size = Vec2::new(960., 540.);
    let point = |v: &Viewer, i: usize| {
        let middle = v.model.faces[v.model.nodes[i].faces.start]
            .iter()
            .copied()
            .sum::<Vec3>()
            / 3.;
        let ndc = (v.camera * v.transforms[i]).project_point3(middle);
        (ndc.truncate() * Vec2::new(0.5, -0.5) + Vec2::splat(0.5)) * size
    };
    let pixel = |image: &[u8], p: Vec2| {
        let i = (p.y as usize * 960 + p.x as usize) * 4;
        [image[i], image[i + 1], image[i + 2]]
    };
    let initial = render(&mut viewer);
    let left = point(&viewer, 1);
    let right = point(&viewer, 2);
    assert_ne!(pixel(&initial, left), [0; 3]);
    assert_ne!(pixel(&initial, right), [0; 3]);
    viewer.press(left, size);
    assert_eq!(viewer.active, 1);
    viewer.gizmo_mut().pose.position.y = 0.55;
    let moved = render(&mut viewer);
    let new_left = point(&viewer, 1);
    assert!(new_left.distance(left) > 80.);
    assert_eq!(pixel(&moved, left), [0; 3]);
    assert_ne!(pixel(&moved, new_left), [0; 3]);
    assert_eq!(pixel(&moved, right), pixel(&initial, right));
    assert_eq!(point(&viewer, 2), right);
    viewer.press(left, size);
    assert!(viewer.selected.is_none());
    viewer.press(new_left, size);
    assert_eq!(viewer.active, 1);
    assert!(viewer.selected.is_some());
    viewer.press(right, size);
    assert_eq!(viewer.active, 2);
    viewer.gizmo_mut().pose.scale = Vec3::new(1.3, 0.8, 1.);
    viewer.gizmo_mut().pose.rotation = glam::Quat::from_rotation_z(0.18);
    let scaled = render(&mut viewer);
    let new_right = point(&viewer, 2);
    assert_ne!(pixel(&scaled, new_right), [0; 3]);
    assert_eq!(point(&viewer, 1), new_left);
    viewer.cycle(true);
    assert_eq!(viewer.active, 0);
    assert!(viewer.selected.is_none() && viewer.show_handles);
    viewer.gizmo_mut().pose.position.y = -0.25;
    let shifted = render(&mut viewer);
    for (i, old) in [(1, new_left), (2, new_right)] {
        let p = point(&viewer, i);
        assert!(p.y > old.y + 40.);
        assert_ne!(pixel(&shifted, p), [0; 3]);
        let ndc = p / size * Vec2::new(2., -2.) + Vec2::new(-1., 1.);
        assert_eq!(
            viewer
                .model
                .pick(&viewer.transforms, viewer.camera, ndc)
                .unwrap()
                .0,
            i
        );
    }
    viewer.cycle(true);
    viewer.gizmo_mut().reset();
    viewer.cycle(true);
    viewer.gizmo_mut().reset();
    viewer.cycle(false);
    viewer.gizmo_mut().history(false);
    assert_eq!(viewer.gizmo().pose.position.y, 0.55);
    assert_eq!(viewer.edits[2].pose, Pose::default());
}

#[test]
#[ignore = "requires a GPU"]
fn material_uv_orientation_tint_and_selection() {
    use canto_canvas::{paint::Canvas, shader::Viewport3D, window::Gpu};
    let (g, _) = Gpu::new(&Instance::default(), None);
    let mut canvas = Canvas::new(&g);
    let target = Viewport3D::new(&g, &mut canvas, "swatches", [960, 540]).unwrap();
    let scene = crate::model::load(std::path::Path::new("swatches.gltf")).unwrap();
    assert!(scene.materials.enabled());
    let mut viewer = Viewer::new(&g.device, &g.queue, Viewport3D::FORMAT, scene);
    viewer.pitch = 0.;
    viewer.yaw = 0.;
    let mut render = |v: &mut Viewer| {
        canvas.frame(&g, target.texture(), 1., |_, _| {});
        let mut encoder = g.device.create_command_encoder(&Default::default());
        v.draw(&g.device, &g.queue, &mut encoder, target.texture(), false);
        g.queue.submit([encoder.finish()]);
        target.read_rgba(&g).unwrap()
    };
    let image = render(&mut viewer);
    let point = |v: &Viewer, face: usize, x: f32, y: f32| {
        let [a, _, b] = v.model.faces[face];
        let p = a + (b - a) * Vec3::new(x, 1. - y, 0.);
        let ndc = v.camera.project_point3(p).truncate();
        Vec2::new(480., 270.) + ndc * Vec2::new(480., -270.)
    };
    let pixel = |pixels: &[u8], pos: Vec2| {
        let at = (pos.y as usize * 960 + pos.x as usize) * 4;
        [pixels[at], pixels[at + 1], pixels[at + 2]]
    };
    let red = point(&viewer, 0, 0.25, 0.25);
    let green = point(&viewer, 0, 0.80, 0.25);
    let blue = point(&viewer, 0, 0.25, 0.75);
    let yellow = point(&viewer, 0, 0.75, 0.75);
    let solid = point(&viewer, 2, 0.3, 0.5);
    assert!(matches!(pixel(&image, red), [160..=255, 0..=70, 0..=70]));
    assert!(matches!(
        pixel(&image, green),
        [0..=70, 150..=255, 70..=115]
    ));
    assert!(matches!(pixel(&image, blue), [0..=70, 50..=100, 160..=255]));
    assert!(matches!(
        pixel(&image, yellow),
        [160..=255, 145..=255, 0..=45]
    ));
    assert!(matches!(
        pixel(&image, solid),
        [185..=210, 70..=90, 42..=62]
    ));
    viewer.press(green, Vec2::new(960., 540.));
    assert_eq!(viewer.active, 0);
    let highlighted = render(&mut viewer);
    assert!(matches!(
        pixel(&highlighted, green),
        [255, 162..=164, 45..=47]
    ));
    assert_eq!(pixel(&image, solid), pixel(&highlighted, solid));
    viewer.press(solid, Vec2::new(960., 540.));
    assert_eq!(viewer.active, 1);
    let next = render(&mut viewer);
    assert_eq!(pixel(&next, green), pixel(&image, green));
    assert!(matches!(pixel(&next, solid), [255, 162..=164, 45..=47]));
}

#[test]
#[ignore = "requires a GPU"]
fn coverage_tracks_cutouts_blend_order_opaque_depth_and_resize() {
    use canto_canvas::{paint::Canvas, shader::Viewport3D, window::Gpu};
    let (g, _) = Gpu::new(&Instance::default(), None);
    let mut canvas = Canvas::new(&g);
    let scene = crate::model::load(std::path::Path::new("transparency.gltf")).unwrap();
    let mut v = Viewer::new(&g.device, &g.queue, Viewport3D::FORMAT, scene);
    v.pitch = 0.;
    for (w, h, yaw, front) in [
        (960, 540, 0., 0),
        (480, 270, std::f32::consts::PI, 1),
        (480, 270, 0., 0),
    ] {
        let target =
            Viewport3D::new(&g, &mut canvas, &format!("scene-{w}-{front}"), [w, h]).unwrap();
        v.yaw = yaw;
        v.show_handles = false;
        v.selected = None;
        let mut render = |v: &mut Viewer| {
            canvas.frame(&g, target.texture(), 1., |_, _| {});
            let mut encoder = g.device.create_command_encoder(&Default::default());
            v.draw(&g.device, &g.queue, &mut encoder, target.texture(), false);
            g.queue.submit([encoder.finish()]);
            target.read_rgba(&g).unwrap()
        };
        let pixels = render(&mut v);
        let mid = 4 * ((h / 2) * w + w / 2) as usize;
        let (r, b) = (pixels[mid], pixels[mid + 2]);
        assert!(
            r > 25 && b > 25 && (r > b) == (front == 0),
            "red {r} blue {b}"
        );
        let size = Vec2::new(w as f32, h as f32);
        // Logical window dimensions differ from the framebuffer by 2x.
        v.press(size * 0.25, size * 0.5);
        assert_eq!(v.active, front);
        assert!(v.selected.is_some());
        let ids = v.coverage.as_ref().unwrap();
        assert_eq!(ids.face(Vec2::ZERO), None);
        assert_eq!(ids.face(Vec2::ONE), None);
        if front == 0 {
            for (node, u) in [(2, 0.04), (4, 0.5)] {
                let [a, _, b] = v.model.faces[v.model.nodes[node].faces.start];
                let p = a + (b - a) * Vec3::new(u, 0.5, 0.);
                let uv =
                    v.camera.project_point3(p).truncate() * Vec2::new(0.5, -0.5) + Vec2::splat(0.5);
                let id = ids.face(uv).unwrap();
                assert!(v.model.nodes[node].faces.contains(&id));
            }
            let highlighted = render(&mut v);
            assert_ne!(&pixels[mid..mid + 3], &highlighted[mid..mid + 3]);
            v.gizmo_mut().pose.position.z = -0.5;
            render(&mut v);
            let face = v.coverage.as_ref().unwrap().face(Vec2::splat(0.5)).unwrap();
            assert!(v.model.nodes[1].faces.contains(&face));
            v.gizmo_mut().reset();
        }
    }
}

#[test]
#[ignore = "GPU readback timing after a completed frame"]
fn coverage_click_cost() {
    use canto_canvas::{paint::Canvas, shader::Viewport3D, window::Gpu};
    let (g, _) = Gpu::new(&Instance::default(), None);
    let mut canvas = Canvas::new(&g);
    let model = crate::model::load(std::path::Path::new("transparency.gltf")).unwrap();
    let target = Viewport3D::new(&g, &mut canvas, "click", [960, 540]).unwrap();
    let mut viewer = Viewer::new(&g.device, &g.queue, Viewport3D::FORMAT, model);
    viewer.yaw = 0.;
    viewer.pitch = 0.;
    let mut encoder = g.device.create_command_encoder(&Default::default());
    viewer.draw(&g.device, &g.queue, &mut encoder, target.texture(), false);
    g.queue.submit([encoder.finish()]);
    g.device.poll(PollType::wait_indefinitely()).unwrap();
    let mut times = Vec::with_capacity(120);
    for i in 0..140 {
        let start = Instant::now();
        viewer.press(
            Vec2::new(480. + (i % 13) as f32, 270.),
            Vec2::new(960., 540.),
        );
        let elapsed = start.elapsed();
        assert!(viewer.selected.is_some() && viewer.active == 0);
        if i >= 20 {
            times.push(elapsed.as_secs_f64() * 1e6);
        }
    }
    times.sort_by(f64::total_cmp);
    println!("pick,{:.3},{:.3}", times[59], times[113]);
}

#[test]
#[ignore = "requires a GPU"]
fn deformed_readback_and_click_follow_the_current_clip() {
    use canto_canvas::{paint::Canvas, shader::Viewport3D, window::Gpu};
    let (g, _) = Gpu::new(&Instance::default(), None);
    let mut canvas = Canvas::new(&g);
    let target = Viewport3D::new(&g, &mut canvas, "reed", [640, 480]).unwrap();
    let scene = crate::model::load(std::path::Path::new("reed.glb")).unwrap();
    let mut viewer = Viewer::new(&g.device, &g.queue, Viewport3D::FORMAT, scene);
    viewer.yaw = 0.;
    viewer.pitch = 0.;
    let mut render = |v: &mut Viewer| {
        canvas.frame(&g, target.texture(), 1., |_, _| {});
        let mut encoder = g.device.create_command_encoder(&Default::default());
        v.draw(&g.device, &g.queue, &mut encoder, target.texture(), false);
        g.queue.submit([encoder.finish()]);
        target.read_rgba(&g).unwrap()
    };
    let rest = render(&mut viewer);
    let bar = Viewer::timeline(640.);
    viewer.press(
        Vec2::new(bar.x + 10. + (bar.w - 20.) * 0.25, bar.y + 30.),
        Vec2::new(640., 480.),
    );
    assert_eq!(viewer.model.rig.as_ref().unwrap().current().unwrap().1, 1.);
    viewer.step_clip(-60);
    assert!(render(&mut viewer) == rest);
    viewer.step_clip(60);
    let bent = render(&mut viewer);
    assert!(bent == render(&mut viewer));
    let find = |a: &[u8], b: &[u8]| {
        let i = a
            .as_chunks::<4>()
            .0
            .iter()
            .zip(b.as_chunks::<4>().0)
            .position(|(a, b)| a[1] > 40 && b[1] == 0)
            .unwrap();
        Vec2::new((i % 640) as f32 + 0.5, (i / 640) as f32 + 0.5)
    };
    let size = Vec2::new(640., 480.);
    viewer.press(find(&rest, &bent), size);
    assert!(viewer.selected.is_none());
    viewer.press(find(&bent, &rest), size);
    assert_eq!(viewer.active, 0);
    assert!(viewer.selected.is_some());
    viewer.selected = None;
    viewer.show_handles = false;
    viewer.next_clip(true);
    assert!(render(&mut viewer) == bent);
    viewer.model.rig.as_mut().unwrap().advance(0.175);
    let half = render(&mut viewer);
    assert!(half != bent && half != rest);
    assert!(half == render(&mut viewer));
    viewer.next_clip(true);
    assert!(half == render(&mut viewer));
    viewer.step_clip(1);
    assert!(
        viewer
            .model
            .rig
            .as_ref()
            .unwrap()
            .blend_progress()
            .is_none()
    );
    viewer.next_clip(false);
    viewer.model.rig.as_mut().unwrap().advance(1.);
    let bow = render(&mut viewer);
    assert!(bow != bent && bow != rest);
    viewer.edits[2].pose.rotation = glam::Quat::from_rotation_z(0.3);
    assert!(render(&mut viewer) != bow);
    viewer.edits[2].reset();
    assert!(render(&mut viewer) == bow);
}

#[test]
#[ignore = "requires a GPU"]
fn morph_default_weights_and_skinned_silhouettes_drive_selection() {
    use canto_canvas::{paint::Canvas, shader::Viewport3D, window::Gpu};
    let (g, _) = Gpu::new(&Instance::default(), None);
    let mut canvas = Canvas::new(&g);
    let target = Viewport3D::new(&g, &mut canvas, "morph", [640, 480]).unwrap();
    let mut render = |v: &mut Viewer| {
        canvas.frame(&g, target.texture(), 1., |_, _| {});
        let mut encoder = g.device.create_command_encoder(&Default::default());
        v.draw(&g.device, &g.queue, &mut encoder, target.texture(), false);
        g.queue.submit([encoder.finish()]);
        target.read_rgba(&g).unwrap()
    };
    for name in ["bud.glb", "bloom.glb"] {
        let scene = crate::model::load(std::path::Path::new(name)).unwrap();
        let mut v = Viewer::new(&g.device, &g.queue, Viewport3D::FORMAT, scene);
        v.yaw = 0.;
        v.pitch = 0.;
        v.distance = 2.6;
        let rig = v.model.rig.as_mut().unwrap();
        let active = rig.current().is_some();
        if active {
            rig.seek(2.);
        }
        let wide = render(&mut v);
        assert!(render(&mut v) == wide);
        let rig = v.model.rig.as_mut().unwrap();
        if active {
            rig.seek(0.);
        } else {
            rig.morph.current.fill(0.);
        }
        let narrow = render(&mut v);
        // Keep the pointer below the timeline and tool buttons, which intercept presses.
        let right = (640 * 120..640 * 360)
            .find(|i| i % 640 > 320 && wide[i * 4 + 1] > 35 && narrow[i * 4 + 1] == 0)
            .unwrap();
        let size = Vec2::new(640., 480.);
        let point = Vec2::new((right % 640) as f32 + 0.5, (right / 640) as f32 + 0.5);
        v.press(point, size);
        assert!(v.selected.is_none());
        let rig = v.model.rig.as_mut().unwrap();
        if active {
            rig.seek(2.);
        } else {
            rig.morph.current.clone_from(&rig.morph.defaults);
        }
        assert!(render(&mut v) == wide);
        assert!(
            v.coverage.as_ref().unwrap().face(point / size).is_some(),
            "{name} {point:?}"
        );
        v.press(point, size);
        assert!(v.selected.is_some());
        assert_eq!(v.active, if active { 4 } else { 1 });
        if active {
            v.selected = None;
            let rig = v.model.rig.as_mut().unwrap();
            rig.seek(1.);
            let bent = render(&mut v);
            v.edits[2].pose.rotation = glam::Quat::from_rotation_z(0.5);
            let edited = render(&mut v);
            assert!((0..640 * 480).any(|i| i % 640 < 320 && bent[i * 4 + 1] != edited[i * 4 + 1]));
            for y in 0..480 {
                let range = (y * 640 + 320) * 4..(y + 1) * 640 * 4;
                assert!(bent[range.clone()] == edited[range]);
            }
        }
    }
}
