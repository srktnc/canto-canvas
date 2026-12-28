use wgpu::*;

pub(super) struct Pyramid {
    encoder: CommandEncoder,
    pipeline: RenderPipeline,
    layout: BindGroupLayout,
}

impl Pyramid {
    pub fn new(device: &Device) -> Self {
        let module = device.create_shader_module(include_wgsl!("mips.wgsl"));
        let pipeline = device.create_render_pipeline(&RenderPipelineDescriptor {
            label: Some("glTF sRGB area downsampling"),
            layout: None,
            vertex: VertexState {
                module: &module,
                entry_point: Some("fullscreen"),
                buffers: &[],
                compilation_options: Default::default(),
            },
            fragment: Some(FragmentState {
                module: &module,
                entry_point: Some("downsample"),
                targets: &[Some(TextureFormat::Rgba8UnormSrgb.into())],
                compilation_options: Default::default(),
            }),
            primitive: Default::default(),
            multisample: Default::default(),
            depth_stencil: None,
            multiview_mask: None,
            cache: None,
        });
        Self {
            encoder: device.create_command_encoder(&Default::default()),
            layout: pipeline.get_bind_group_layout(0),
            pipeline,
        }
    }
    pub fn generate(&mut self, device: &Device, texture: &Texture) {
        let level = |i| {
            texture.create_view(&TextureViewDescriptor {
                base_mip_level: i,
                mip_level_count: Some(1),
                ..Default::default()
            })
        };
        let mut src = level(0);
        for i in 1..texture.mip_level_count() {
            let dst = level(i);
            let input = device.create_bind_group(&BindGroupDescriptor {
                label: None,
                layout: &self.layout,
                entries: &[BindGroupEntry {
                    binding: 0,
                    resource: BindingResource::TextureView(&src),
                }],
            });
            {
                let mut pass = self.encoder.begin_render_pass(&RenderPassDescriptor {
                    color_attachments: &[Some(RenderPassColorAttachment {
                        view: &dst,
                        resolve_target: None,
                        depth_slice: None,
                        ops: Operations {
                            load: LoadOp::Clear(Color::TRANSPARENT),
                            store: StoreOp::Store,
                        },
                    })],
                    ..Default::default()
                });
                pass.set_pipeline(&self.pipeline);
                pass.set_bind_group(0, &input, &[]);
                pass.draw(0..3, 0..1);
            }
            src = dst;
        }
    }
    pub fn submit(self, queue: &Queue) {
        queue.submit([self.encoder.finish()]);
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    #[ignore = "requires a GPU"]
    fn linear_average_includes_odd_edges_and_single_pixel_axes() {
        let (g, _) = canto_canvas::window::Gpu::new(&Instance::default(), None);
        for (width, height) in [(5, 3), (1, 5), (5, 1)] {
            let size = Extent3d {
                width,
                height,
                depth_or_array_layers: 1,
            };
            let tex = g.device.create_texture(&TextureDescriptor {
                label: None,
                size,
                mip_level_count: size.max_mips(TextureDimension::D2),
                sample_count: 1,
                dimension: TextureDimension::D2,
                format: TextureFormat::Rgba8UnormSrgb,
                usage: TextureUsages::TEXTURE_BINDING
                    | TextureUsages::RENDER_ATTACHMENT
                    | TextureUsages::COPY_DST
                    | TextureUsages::COPY_SRC,
                texture_binding_view_dimension: None,
                view_formats: &[],
            });
            let mut pixels = Vec::new();
            for y in 0..height {
                for x in 0..width {
                    let edge = if width == 1 { y == 4 } else { x == 4 };
                    pixels.extend([
                        if x == 2 { 255u8 } else { 0 },
                        if y == 2 { 255 } else { 0 },
                        if edge { 255 } else { 0 },
                        if edge { 255 } else { 0 },
                    ]);
                }
            }
            g.queue.write_texture(
                tex.as_image_copy(),
                &pixels,
                TexelCopyBufferLayout {
                    offset: 0,
                    bytes_per_row: Some(width * 4),
                    rows_per_image: Some(height),
                },
                size,
            );
            let mut chain = Pyramid::new(&g.device);
            chain.generate(&g.device, &tex);
            chain.submit(&g.queue);
            let read = g.device.create_buffer(&BufferDescriptor {
                label: None,
                size: 4,
                usage: BufferUsages::MAP_READ | BufferUsages::COPY_DST,
                mapped_at_creation: false,
            });
            let mut encoder = g.device.create_command_encoder(&Default::default());
            encoder.copy_texture_to_buffer(
                TexelCopyTextureInfo {
                    mip_level: 2,
                    ..tex.as_image_copy()
                },
                TexelCopyBufferInfo {
                    buffer: &read,
                    layout: Default::default(),
                },
                Extent3d {
                    width: 1,
                    height: 1,
                    depth_or_array_layers: 1,
                },
            );
            g.queue.submit([encoder.finish()]);
            let slice = read.slice(..);
            let (tx, rx) = std::sync::mpsc::channel();
            slice.map_async(MapMode::Read, move |result| tx.send(result).unwrap());
            g.device.poll(PollType::wait_indefinitely()).unwrap();
            rx.recv().unwrap().unwrap();
            let pixel = slice.get_mapped_range().unwrap();
            // One column in five is 0.2 linear, approximately 124 in sRGB.
            // Alpha stores linear coverage, approximately 51 instead.
            let expected = [
                if width == 1 { 0 } else { 124 },
                match height {
                    1 => 0,
                    3 => 156,
                    _ => 124,
                },
                124,
                51,
            ];
            for (&got, want) in pixel.iter().zip(expected) {
                assert!(got.abs_diff(want) <= 2, "{width}x{height}: {got} vs {want}");
            }
        }
    }
}
