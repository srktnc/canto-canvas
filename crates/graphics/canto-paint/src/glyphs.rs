//! Optional static, pixel-aligned glyphs rendered with one R8 page and one draw.
use super::Color;
use canto_text::{OutlineFace, ShapedRun};
use wgpu::{self as w, util::DeviceExt};
const EDGE: u32 = 1024;

/// All runs must use the supplied face and size. Rebuild when the viewport changes.
pub struct GlyphBatch {
    pipeline: w::RenderPipeline,
    group: w::BindGroup,
    instances: w::Buffer,
    count: u32,
}
impl GlyphBatch {
    /// Place runs at physical baseline positions on a single-sample RGBA8 target.
    pub fn new<'a>(
        device: &w::Device,
        queue: &w::Queue,
        [width, height]: [u32; 2],
        face: &OutlineFace<'_>,
        px: f32,
        runs: impl IntoIterator<Item = (&'a ShapedRun, [f32; 2], Color)>,
    ) -> Result<Self, String> {
        if width == 0 || height == 0 || !px.is_finite() || px <= 0. || px > 512. {
            return Err("invalid glyph size or viewport".into());
        }
        let mut slots = canto_atlas::GlyphPage::new(EDGE as usize, EDGE as usize);
        let mut cells = std::collections::HashMap::new();
        let texture = device.create_texture(&w::TextureDescriptor {
            label: Some("Canto glyph coverage"),
            size: w::Extent3d {
                width: EDGE,
                height: EDGE,
                depth_or_array_layers: 1,
            },
            format: w::TextureFormat::R8Unorm,
            dimension: w::TextureDimension::D2,
            mip_level_count: 1,
            sample_count: 1,
            view_formats: &[],
            texture_binding_view_dimension: None,
            usage: w::TextureUsages::COPY_DST | w::TextureUsages::TEXTURE_BINDING,
        });
        let mut data: Vec<[[u8; 4]; 12]> = Vec::new();
        let sx = 2. / width as f32;
        let sy = -2. / height as f32;
        for (run, origin, c) in runs {
            for g in &run.glyphs {
                let cell = match cells.entry(g.glyph) {
                    std::collections::hash_map::Entry::Occupied(entry) => *entry.get(),
                    std::collections::hash_map::Entry::Vacant(entry) => {
                        let Some(mask) = face.coverage(g.glyph, px) else {
                            entry.insert(None);
                            continue;
                        };
                        let (x, y) = slots
                            .add_rect(mask.width as usize, mask.height as usize)
                            .ok_or("glyph page is full")?;
                        queue.write_texture(
                            w::TexelCopyTextureInfo {
                                texture: &texture,
                                mip_level: 0,
                                aspect: w::TextureAspect::All,
                                origin: w::Origin3d {
                                    x: x as u32,
                                    y: y as u32,
                                    z: 0,
                                },
                            },
                            &mask.alpha,
                            w::TexelCopyBufferLayout {
                                offset: 0,
                                bytes_per_row: Some(mask.width),
                                rows_per_image: None,
                            },
                            w::Extent3d {
                                width: mask.width,
                                height: mask.height,
                                depth_or_array_layers: 1,
                            },
                        );
                        *entry.insert(Some([
                            x as f32,
                            y as f32,
                            mask.width as f32,
                            mask.height as f32,
                            mask.left as f32,
                            mask.top as f32,
                        ]))
                    }
                };
                let Some([u, v, w, h, left, top]) = cell else {
                    continue;
                };
                let x = (origin[0] + g.x).round() + left;
                let y = (origin[1] + g.y).round() + top;
                if !x.is_finite() || !y.is_finite() || data.len() >= 1_048_576 {
                    return Err("invalid or oversized glyph run".into());
                }
                data.push(
                    [
                        x * sx - 1.,
                        y * sy + 1.,
                        w * sx,
                        h * sy,
                        u,
                        v,
                        w,
                        h,
                        c.r * c.a,
                        c.g * c.a,
                        c.b * c.a,
                        c.a,
                    ]
                    .map(f32::to_le_bytes),
                );
            }
        }
        if data.is_empty() {
            return Err("no outline glyphs".into());
        }
        let instances = device.create_buffer_init(&w::util::BufferInitDescriptor {
            label: Some("Canto glyph positions"),
            contents: data.as_flattened().as_flattened(),
            usage: w::BufferUsages::VERTEX,
        });
        let shader = device.create_shader_module(w::ShaderModuleDescriptor {
            label: Some("Canto glyphs"),
            source: w::ShaderSource::Wgsl(include_str!("glyphs.wgsl").into()),
        });
        let pipeline = device.create_render_pipeline(&w::RenderPipelineDescriptor {
            label: Some("Canto glyphs"),
            layout: None,
            vertex: w::VertexState {
                module: &shader,
                entry_point: Some("vs"),
                compilation_options: Default::default(),
                buffers: &[Some(w::VertexBufferLayout {
                    array_stride: 48,
                    step_mode: w::VertexStepMode::Instance,
                    attributes: &w::vertex_attr_array![0=>Float32x4,1=>Float32x4,2=>Float32x4],
                })],
            },
            fragment: Some(w::FragmentState {
                module: &shader,
                entry_point: Some("fs"),
                compilation_options: Default::default(),
                targets: &[Some(w::ColorTargetState {
                    format: w::TextureFormat::Rgba8Unorm,
                    blend: Some(w::BlendState::PREMULTIPLIED_ALPHA_BLENDING),
                    write_mask: w::ColorWrites::ALL,
                })],
            }),
            primitive: w::PrimitiveState {
                topology: w::PrimitiveTopology::TriangleStrip,
                ..Default::default()
            },
            multisample: Default::default(),
            depth_stencil: None,
            cache: None,
            multiview_mask: None,
        });
        let group = device.create_bind_group(&w::BindGroupDescriptor {
            label: Some("Canto glyph page"),
            layout: &pipeline.get_bind_group_layout(0),
            entries: &[w::BindGroupEntry {
                binding: 0,
                resource: w::BindingResource::TextureView(
                    &texture.create_view(&Default::default()),
                ),
            }],
        });
        Ok(Self {
            pipeline,
            group,
            instances,
            count: data.len() as u32,
        })
    }
    pub fn draw(&self, pass: &mut w::RenderPass<'_>) {
        pass.set_pipeline(&self.pipeline);
        pass.set_bind_group(0, &self.group, &[]);
        pass.set_vertex_buffer(0, self.instances.slice(..));
        pass.draw(0..4, 0..self.count);
    }
}
