use wgpu::*;

pub(super) struct Pyramid {
    encoder: CommandEncoder,
    pipeline: RenderPipeline,
    layout: BindGroupLayout,
}

impl Pyramid {
    pub fn new(device: &Device, format: TextureFormat) -> Self {
        let module = device.create_shader_module(include_wgsl!("mips.wgsl"));
        let pipeline = device.create_render_pipeline(&RenderPipelineDescriptor {
            label: Some("glTF area downsampling"),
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
                targets: &[Some(format.into())],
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

// For small power-of-two base colors the upload is cheaper than creating
// an extra pipeline. A one-texel axis repeats its only sample.
pub(super) fn append_small(data: &mut Vec<u8>, mut w: usize, mut h: usize, srgb: bool) {
    debug_assert!(w.is_power_of_two() && h.is_power_of_two());
    static DECODE: std::sync::LazyLock<[f32; 256]> = std::sync::LazyLock::new(|| {
        std::array::from_fn(|i| {
            let s = i as f32 / 255.;
            if s <= 0.04045 {
                s / 12.92
            } else {
                ((s + 0.055) / 1.055).powf(2.4)
            }
        })
    });
    let lut = &*DECODE;
    let mut offset = 0;
    data.reserve(data.len());
    while w > 1 || h > 1 {
        let (nw, nh) = ((w / 2).max(1), (h / 2).max(1));
        let dx = if w > 1 { 4 } else { 0 };
        let dy = if h > 1 { 4 * w } else { 0 };
        for y in 0..nh {
            for x in 0..nw {
                let a = offset + 8 * (y * w + x);
                let samples = [a, a + dx, a + dy, a + dx + dy];
                if !srgb {
                    for channel in 0..4 {
                        let sum = samples
                            .iter()
                            .map(|&i| u16::from(data[i + channel]))
                            .sum::<u16>();
                        data.push(((sum + 2) / 4) as u8);
                    }
                    continue;
                }
                for channel in 0..3 {
                    let v = samples
                        .iter()
                        .map(|&i| lut[data[i + channel] as usize])
                        .sum::<f32>()
                        * 0.25;
                    let s = if v <= 0.0031308 {
                        12.92 * v
                    } else {
                        1.055 * v.powf(1. / 2.4) - 0.055
                    };
                    data.push((s * 255.).round() as u8);
                }
                let alpha = samples.iter().map(|&i| u16::from(data[i + 3])).sum::<u16>();
                data.push(((alpha + 2) / 4) as u8);
            }
        }
        offset += 4 * w * h;
        (w, h) = (nw, nh);
    }
}

#[test]
fn small_chains_keep_linear_color_alpha_and_thin_axes() {
    for (w, h, texels) in [(1, 8, 15), (8, 1, 15), (4, 8, 43), (16, 2, 47), (2, 2, 5)] {
        let mut data = [0, 0, 0, 0, 255, 255, 255, 255].repeat(w * h / 2);
        append_small(&mut data, w, h, true);
        assert_eq!(data.len(), texels * 4);
        assert!(
            data[w * h * 4..]
                .as_chunks::<4>()
                .0
                .iter()
                .all(|p| *p == [188, 188, 188, 128])
        );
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
            let mut chain = Pyramid::new(&g.device, TextureFormat::Rgba8UnormSrgb);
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
