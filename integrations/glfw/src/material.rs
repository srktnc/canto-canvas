//! Per-primitive base color and texture coordinates for glTF triangles.
mod mips;
use canto_host::Result;
use gltf::material::AlphaMode;
use gltf::texture::{MagFilter, MinFilter, WrappingMode};
use std::{collections::HashMap, ops::Range, path::Path};
use wgpu::{util::DeviceExt, *};

#[derive(Default)]
pub struct Materials {
    uv: Vec<[f32; 2]>,
    runs: Vec<(Range<u32>, Option<usize>)>,
    entries: HashMap<Option<usize>, Base>,
    images: HashMap<usize, Image>,
}

struct Base {
    mode: AlphaMode,
    cutoff: f32,
    factor: [f32; 4],
    image: Option<usize>,
    sampler: SamplerDescriptor<'static>,
}
struct Image {
    width: u32,
    height: u32,
    rgba: Vec<u8>,
}
fn address(wrap: WrappingMode) -> AddressMode {
    match wrap {
        WrappingMode::ClampToEdge => AddressMode::ClampToEdge,
        WrappingMode::Repeat => AddressMode::Repeat,
        WrappingMode::MirroredRepeat => AddressMode::MirrorRepeat,
    }
}
fn configure_minification(s: &mut SamplerDescriptor<'_>, filter: Option<MinFilter>) {
    use MinFilter::*;
    // Keep the original single-level linear behavior for an omitted filter.
    let filter = filter.unwrap_or(Linear);
    s.min_filter = match filter {
        Nearest | NearestMipmapLinear | NearestMipmapNearest => FilterMode::Nearest,
        _ => FilterMode::Linear,
    };
    s.mipmap_filter = match filter {
        NearestMipmapLinear | LinearMipmapLinear => MipmapFilterMode::Linear,
        _ => MipmapFilterMode::Nearest,
    };
    if matches!(filter, Nearest | Linear) {
        s.lod_max_clamp = 0.;
    }
}

impl Base {
    fn new(m: &gltf::Material<'_>) -> Self {
        let pbr = m.pbr_metallic_roughness();
        let mut sampler = SamplerDescriptor::default();
        let image = pbr.base_color_texture().map(|info| {
            let texture = info.texture();
            let s = texture.sampler();
            sampler.address_mode_u = address(s.wrap_s());
            sampler.address_mode_v = address(s.wrap_t());
            sampler.mag_filter = if s.mag_filter() == Some(MagFilter::Nearest) {
                FilterMode::Nearest
            } else {
                FilterMode::Linear
            };
            configure_minification(&mut sampler, s.min_filter());
            texture.source().index()
        });
        // Negative alpha marks missing materials for the original height tint.
        let factor = if m.index().is_some() {
            pbr.base_color_factor()
        } else {
            [1., 1., 1., -1.]
        };
        Self {
            mode: m.alpha_mode(),
            cutoff: m.alpha_cutoff().unwrap_or(0.5),
            factor,
            image,
            sampler,
        }
    }
}

impl Image {
    fn decode(data: gltf::image::Data) -> Result<Self> {
        use gltf::image::Format::*;
        let gltf::image::Data {
            width,
            height,
            pixels,
            format,
        } = data;
        if width == 0 || height == 0 || width.max(height) > 8192 || width * height > 16_777_216 {
            return Err("unsupported image dimensions".into());
        }
        let channels = match format {
            R8 => 1,
            R8G8 => 2,
            R8G8B8 => 3,
            R8G8B8A8 => 4,
            _ => return Err("expected an 8-bit base-color image".into()),
        };
        if pixels.len() != width as usize * height as usize * channels {
            return Err("invalid image byte count".into());
        }
        let rgba = if channels == 4 {
            pixels
        } else {
            let mut rgba = Vec::with_capacity(width as usize * height as usize * 4);
            for p in pixels.chunks_exact(channels) {
                rgba.extend(match p {
                    [v] => [*v, *v, *v, 255],
                    [v, a] => [*v, *v, *v, *a],
                    [r, g, b] => [*r, *g, *b, 255],
                    _ => unreachable!(),
                });
            }
            rgba
        };
        Ok(Self {
            width,
            height,
            rgba,
        })
    }
    fn upload(
        mut self,
        device: &Device,
        queue: &Queue,
        mipmapped: bool,
        pyramid: &mut Option<mips::Pyramid>,
    ) -> TextureView {
        let size = Extent3d {
            width: self.width,
            height: self.height,
            depth_or_array_layers: 1,
        };
        let levels = if mipmapped {
            size.max_mips(TextureDimension::D2)
        } else {
            1
        };
        let mut usage = TextureUsages::TEXTURE_BINDING | TextureUsages::COPY_DST;
        let small = levels > 1
            && self.width.max(self.height) <= 128
            && self.width.is_power_of_two()
            && self.height.is_power_of_two();
        if levels > 1 && !small {
            usage |= TextureUsages::RENDER_ATTACHMENT;
        }
        let desc = TextureDescriptor {
            label: Some("glTF base color"),
            size,
            mip_level_count: levels,
            sample_count: 1,
            dimension: TextureDimension::D2,
            format: TextureFormat::Rgba8UnormSrgb,
            usage,
            texture_binding_view_dimension: None,
            view_formats: &[],
        };
        if levels == 1 || small {
            if small {
                mips::append_small(&mut self.rgba, self.width as usize, self.height as usize);
            }
            return device
                .create_texture_with_data(
                    queue,
                    &desc,
                    util::TextureDataOrder::LayerMajor,
                    &self.rgba,
                )
                .create_view(&Default::default());
        }
        let tex = device.create_texture(&desc);
        queue.write_texture(
            tex.as_image_copy(),
            &self.rgba,
            TexelCopyBufferLayout {
                offset: 0,
                bytes_per_row: Some(self.width * 4),
                rows_per_image: Some(self.height),
            },
            size,
        );
        pyramid
            .get_or_insert_with(|| mips::Pyramid::new(device))
            .generate(device, &tex);
        tex.create_view(&Default::default())
    }
}

impl Materials {
    pub fn add(
        &mut self,
        material: gltf::Material<'_>,
        indices: &[u32],
        coords: Option<Vec<[f32; 2]>>,
    ) -> Result<()> {
        if indices.is_empty() {
            return Ok(());
        }
        let key = material.index();
        self.entries
            .entry(key)
            .or_insert_with(|| Base::new(&material));
        let start = self.runs.last().map_or(0, |(r, _)| r.end);
        let end = start
            .checked_add(u32::try_from(indices.len())?)
            .ok_or("too many vertices")?;
        if let Some(coords) = coords {
            self.uv.resize(start as usize, [0.; 2]);
            for &index in indices {
                let uv = *coords.get(index as usize).ok_or("invalid UV index")?;
                if !uv.iter().all(|n| n.is_finite()) {
                    return Err("non-finite UV".into());
                }
                self.uv.push(uv);
            }
        }
        if let Some((last, previous)) = self.runs.last_mut()
            && *previous == key
            && self.entries[&key].mode != AlphaMode::Blend
        {
            last.end = end;
        } else {
            self.runs.push((start..end, key));
        }
        Ok(())
    }
    pub fn load(
        &mut self,
        doc: &gltf::Document,
        base: Option<&Path>,
        buffers: &[gltf::buffer::Data],
    ) -> Result<()> {
        let used: std::collections::HashSet<_> =
            self.entries.values().filter_map(|m| m.image).collect();
        for image in doc.images().filter(|img| used.contains(&img.index())) {
            let data = gltf::image::Data::from_source(image.source(), base, buffers)?;
            self.images.insert(image.index(), Image::decode(data)?);
        }
        Ok(())
    }
    pub fn enabled(&self) -> bool {
        self.entries.keys().any(Option::is_some)
    }
    pub fn alpha(&self) -> bool {
        self.entries.values().any(|m| m.mode != AlphaMode::Opaque)
    }
    pub fn blends(&self) -> bool {
        self.entries.values().any(|m| m.mode == AlphaMode::Blend)
    }
    pub fn upload(
        mut self,
        d: &Device,
        q: &Queue,
        pipeline: &RenderPipeline,
        blend: Option<&RenderPipeline>,
        model: &crate::model::Scene,
    ) -> GpuMaterials {
        let mip_images: std::collections::HashSet<_> = self
            .entries
            .values()
            .filter(|m| m.sampler.lod_max_clamp > 0.)
            .filter_map(|m| m.image)
            .collect();
        let mut pyramid = None;
        let mut views = HashMap::new();
        for (id, img) in self.images.drain() {
            let generate = mip_images.contains(&id) && img.width.max(img.height) > 1;
            views.insert(id, img.upload(d, q, generate, &mut pyramid));
        }
        if let Some(builder) = pyramid {
            builder.submit(q);
        }
        let white = Image {
            width: 1,
            height: 1,
            rgba: vec![255; 4],
        }
        .upload(d, q, false, &mut None);
        let layout = pipeline.get_bind_group_layout(1);
        let blend_layout = blend.map(|p| p.get_bind_group_layout(1));
        let mut groups = HashMap::new();
        for (id, base) in self.entries {
            let transparent = base.mode == AlphaMode::Blend;
            let mut params = [0f32; 8];
            params[..4].copy_from_slice(&base.factor);
            params[4] = if base.mode == AlphaMode::Mask {
                base.cutoff
            } else {
                -1.
            };
            params[5] = if transparent { 1. } else { 0. };
            let factor = d.create_buffer_init(&util::BufferInitDescriptor {
                label: Some("baseColorFactor"),
                contents: bytemuck::cast_slice(&params),
                usage: BufferUsages::UNIFORM,
            });
            let sampler = d.create_sampler(&base.sampler);
            let view = base.image.map_or(&white, |i| &views[&i]);
            groups.insert(
                id,
                (
                    transparent,
                    d.create_bind_group(&BindGroupDescriptor {
                        label: None,
                        layout: if transparent {
                            blend_layout.as_ref().unwrap()
                        } else {
                            &layout
                        },
                        entries: &[
                            BindGroupEntry {
                                binding: 0,
                                resource: factor.as_entire_binding(),
                            },
                            BindGroupEntry {
                                binding: 1,
                                resource: BindingResource::TextureView(view),
                            },
                            BindGroupEntry {
                                binding: 2,
                                resource: BindingResource::Sampler(&sampler),
                            },
                        ],
                    }),
                ),
            );
        }
        self.uv
            .resize(self.runs.last().unwrap().0.end as usize, [0.; 2]);
        let uv = d.create_buffer_init(&util::BufferInitDescriptor {
            label: Some("glTF UV"),
            contents: bytemuck::cast_slice(&self.uv),
            usage: BufferUsages::VERTEX,
        });
        let mut opaque = Vec::new();
        let mut layers = Vec::new();
        for (range, key) in self.runs {
            let (transparent, group) = &groups[&key];
            if *transparent {
                // Blended runs never merge across primitive or node boundaries.
                let first = range.start as usize / 3;
                let last = range.end as usize / 3;
                let node = model.nodes.partition_point(|n| n.faces.end <= first);
                let faces = &model.faces[first..last];
                let center =
                    faces.iter().flatten().copied().sum::<glam::Vec3>() / (range.len() as f32);
                layers.push(Layer {
                    range,
                    group: group.clone(),
                    node,
                    center,
                    depth: 0.,
                });
            } else {
                opaque.push((range, group.clone()));
            }
        }
        GpuMaterials { uv, opaque, layers }
    }
}

struct Layer {
    range: Range<u32>,
    group: BindGroup,
    node: usize,
    center: glam::Vec3,
    depth: f32,
}

pub struct GpuMaterials {
    uv: Buffer,
    opaque: Vec<(Range<u32>, BindGroup)>,
    layers: Vec<Layer>,
}
impl GpuMaterials {
    pub fn draw(
        &mut self,
        pass: &mut RenderPass<'_>,
        blend: Option<&(RenderPipeline, BindGroup)>,
        camera: glam::Mat4,
        transforms: &[glam::Mat4],
    ) {
        pass.set_vertex_buffer(1, self.uv.slice(..));
        for (range, group) in &self.opaque {
            pass.set_bind_group(1, group, &[]);
            pass.draw(range.clone(), 0..1);
        }
        if let Some((pipeline, nodes)) = blend {
            // Perspective clip W is signed camera distance along the view axis.
            for layer in &mut self.layers {
                layer.depth = (camera * transforms[layer.node] * layer.center.extend(1.)).w;
            }
            self.layers.sort_unstable_by(|a, b| {
                b.depth
                    .total_cmp(&a.depth)
                    .then(a.range.start.cmp(&b.range.start))
            });
            pass.set_pipeline(pipeline);
            pass.set_bind_group(0, nodes, &[]);
            for layer in &self.layers {
                pass.set_bind_group(1, &layer.group, &[]);
                pass.draw(layer.range.clone(), 0..1);
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn uv_sets_and_material_ranges_follow_index_order() {
        let scene = crate::model::load(Path::new("swatches.gltf")).unwrap();
        let m = scene.materials;
        assert_eq!(m.runs, [(0..6, Some(0)), (6..12, Some(1))]);
        assert_eq!(
            m.uv,
            [[0., 1.], [1., 1.], [1., 0.], [0., 1.], [1., 0.], [0., 0.]]
        );
        assert_eq!(m.images.len(), 1);
        assert_eq!(
            m.entries[&Some(0)].sampler.address_mode_u,
            AddressMode::ClampToEdge
        );
        assert_eq!(m.entries[&Some(0)].sampler.mag_filter, FilterMode::Nearest);
        let unpainted = crate::model::load(Path::new("assembly.gltf")).unwrap();
        assert!(!unpainted.materials.enabled());
        assert!(unpainted.materials.uv.is_empty());
    }
    #[test]
    fn expands_image_channels_and_rejects_invalid_lengths() {
        use gltf::image::{Data, Format::*};
        for (format, pixels, expected) in [
            (R8, vec![70], [70, 70, 70, 255]),
            (R8G8, vec![70, 3], [70, 70, 70, 3]),
            (R8G8B8, vec![1, 2, 3], [1, 2, 3, 255]),
            (R8G8B8A8, vec![1, 2, 3, 4], [1, 2, 3, 4]),
        ] {
            assert_eq!(
                Image::decode(Data {
                    width: 1,
                    height: 1,
                    format,
                    pixels
                })
                .unwrap()
                .rgba,
                expected
            );
        }
        assert!(
            Image::decode(Data {
                width: 2,
                height: 1,
                format: R8,
                pixels: vec![0]
            })
            .is_err()
        );
    }
}

#[test]
fn minification_preserves_texel_and_mip_filters_independently() {
    use MinFilter::*;
    for (filter, nearest, linear_mips, enabled) in [
        (None, false, false, false),
        (Some(Nearest), true, false, false),
        (Some(Linear), false, false, false),
        (Some(NearestMipmapNearest), true, false, true),
        (Some(LinearMipmapNearest), false, false, true),
        (Some(NearestMipmapLinear), true, true, true),
        (Some(LinearMipmapLinear), false, true, true),
    ] {
        let mut sampler = SamplerDescriptor::default();
        configure_minification(&mut sampler, filter);
        assert_eq!(sampler.min_filter == FilterMode::Nearest, nearest);
        assert_eq!(
            sampler.mipmap_filter == MipmapFilterMode::Linear,
            linear_mips
        );
        assert_eq!(sampler.lod_max_clamp > 0., enabled);
    }
}
