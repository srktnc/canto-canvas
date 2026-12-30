//! Optional device-resident, ordered solid tile stream.
use wgpu::{self as w, util::DeviceExt};

/// Axis-aligned NDC bounds (min x/y, max x/y) and premultiplied RGBA.
pub type Tile = [f32; 8];
pub struct IndirectTiles {
    pipeline: w::RenderPipeline,
    group: w::BindGroup,
    args: w::Buffer,
    cull: w::ComputePipeline,
    visible: w::BindGroup,
}
impl IndirectTiles {
    /// Initialize an immutable tile set for a single device.
    pub fn new(device: &w::Device, tiles: &[Tile]) -> Result<Self, String> {
        let limits = device.limits();
        let bytes = std::mem::size_of_val(tiles) as u64;
        if tiles.is_empty()
            || bytes > limits.max_buffer_size
            || bytes > u64::from(limits.max_storage_buffer_binding_size)
            || limits.max_storage_buffers_per_shader_stage < 3
            || limits.max_compute_invocations_per_workgroup < 64
            || limits.max_compute_workgroup_size_x < 64
            || tiles.len() > 1_048_576
            || tiles
                .iter()
                .any(|t| t.iter().any(|x| !x.is_finite()) || t[0] > t[2] || t[1] > t[3])
        {
            return Err("invalid or unsupported indirect tile stream".into());
        }
        let shader = device.create_shader_module(w::ShaderModuleDescriptor {
            label: Some("Canto indirect tiles"),
            source: w::ShaderSource::Wgsl(include_str!("indirect.wgsl").into()),
        });
        let pipeline = device.create_render_pipeline(&w::RenderPipelineDescriptor {
            label: Some("Canto indirect tiles"),
            layout: None,
            vertex: w::VertexState {
                module: &shader,
                entry_point: Some("vs"),
                compilation_options: Default::default(),
                buffers: &[],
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
        let buffer = |contents: &[u8], usage| {
            device.create_buffer_init(&w::util::BufferInitDescriptor {
                label: Some("Canto indirect"),
                usage,
                contents,
            })
        };
        let data: Vec<_> = tiles.iter().flatten().map(|x| x.to_le_bytes()).collect();
        let input = buffer(data.as_flattened(), w::BufferUsages::STORAGE);
        let ids: Vec<_> = (0..tiles.len() as u32).map(u32::to_le_bytes).collect();
        let order = buffer(ids.as_flattened(), w::BufferUsages::STORAGE);
        let args = buffer(
            [4, tiles.len() as u32, 0, 0]
                .map(u32::to_le_bytes)
                .as_flattened(),
            w::BufferUsages::INDIRECT | w::BufferUsages::STORAGE,
        );
        let group = device.create_bind_group(&w::BindGroupDescriptor {
            label: Some("Canto indirect source"),
            layout: &pipeline.get_bind_group_layout(0),
            entries: &[
                w::BindGroupEntry {
                    binding: 0,
                    resource: input.as_entire_binding(),
                },
                w::BindGroupEntry {
                    binding: 1,
                    resource: order.as_entire_binding(),
                },
            ],
        });
        let shader = device.create_shader_module(w::ShaderModuleDescriptor {
            label: Some("Canto tile visibility"),
            source: w::ShaderSource::Wgsl(include_str!("cull.wgsl").into()),
        });
        let cull = device.create_compute_pipeline(&w::ComputePipelineDescriptor {
            label: Some("Canto stable compaction"),
            layout: None,
            module: &shader,
            entry_point: Some("cull"),
            compilation_options: Default::default(),
            cache: None,
        });
        let visible = device.create_bind_group(&w::BindGroupDescriptor {
            label: Some("Canto tile list"),
            layout: &cull.get_bind_group_layout(0),
            entries: &[
                w::BindGroupEntry {
                    binding: 0,
                    resource: input.as_entire_binding(),
                },
                w::BindGroupEntry {
                    binding: 1,
                    resource: order.as_entire_binding(),
                },
                w::BindGroupEntry {
                    binding: 2,
                    resource: args.as_entire_binding(),
                },
            ],
        });
        Ok(Self {
            cull,
            visible,
            pipeline,
            group,
            args,
        })
    }
    /// Compact the visible tile indices on the GPU before drawing.
    /// For immutable content subsequent frames may reuse the compacted stream.
    pub fn cull(&self, encoder: &mut w::CommandEncoder) {
        let mut pass = encoder.begin_compute_pass(&Default::default());
        pass.set_pipeline(&self.cull);
        pass.set_bind_group(0, &self.visible, &[]);
        pass.dispatch_workgroups(1, 1, 1);
    }
    /// Draw in the host's RGBA8, single-sample pass. The host owns submission.
    pub fn draw(&self, pass: &mut w::RenderPass<'_>) {
        pass.set_pipeline(&self.pipeline);
        pass.set_bind_group(0, &self.group, &[]);
        pass.draw_indirect(&self.args, 0);
    }
}
