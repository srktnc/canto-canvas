//! Per-primitive base color and texture coordinates for glTF triangles.
mod mips;
use canto_host::Result;
use gltf::material::AlphaMode;
use gltf::texture::{MagFilter, MinFilter, WrappingMode};
use std::{collections::HashMap, ops::Range, path::Path};
use wgpu::{util::DeviceExt, *};

#[derive(Default)]
pub struct Materials {
    uv: Vec<[f32; 10]>,
    runs: Vec<(Range<u32>, Option<usize>)>,
    entries: HashMap<Option<usize>, Base>,
    images: HashMap<(usize, bool), Image>,
}

struct Base {
    mode: AlphaMode,
    cutoff: f32,
    factor: [f32; 4],
    metallic: f32,
    roughness: f32,
    strength: f32,
    maps: [Map; 3],
}
struct Map {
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
        let map = |source: Option<gltf::Texture<'_>>| {
            let mut sampler = SamplerDescriptor::default();
            let image = source.map(|texture| {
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
            Map { image, sampler }
        };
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
            metallic: pbr.metallic_factor(),
            roughness: pbr.roughness_factor(),
            strength: m.normal_texture().map_or(0., |n| n.scale()),
            maps: [
                map(pbr.base_color_texture().map(|t| t.texture())),
                map(pbr.metallic_roughness_texture().map(|t| t.texture())),
                map(m.normal_texture().map(|t| t.texture())),
            ],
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
        srgb: bool,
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
            format: if srgb {
                TextureFormat::Rgba8UnormSrgb
            } else {
                TextureFormat::Rgba8Unorm
            },
            usage,
            texture_binding_view_dimension: None,
            view_formats: &[],
        };
        if levels == 1 || small {
            if small {
                mips::append_small(
                    &mut self.rgba,
                    self.width as usize,
                    self.height as usize,
                    srgb,
                );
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
            .get_or_insert_with(|| mips::Pyramid::new(device, desc.format))
            .generate(device, &tex);
        tex.create_view(&Default::default())
    }
}

impl Materials {
    pub fn add(
        &mut self,
        material: gltf::Material<'_>,
        indices: &[u32],
        coords: [Option<Vec<[f32; 2]>>; 3],
        tangents: Option<Vec<[f32; 4]>>,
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
        if coords.iter().any(Option::is_some) || tangents.is_some() {
            self.uv.resize(start as usize, [0.; 10]);
            for &index in indices {
                let mut attr = [0.; 10];
                for (i, map) in coords.iter().enumerate() {
                    if let Some(values) = map {
                        let uv = values.get(index as usize).ok_or("invalid UV index")?;
                        attr[i * 2..i * 2 + 2].copy_from_slice(uv);
                    }
                }
                if let Some(t) = &tangents {
                    attr[6..]
                        .copy_from_slice(t.get(index as usize).ok_or("invalid tangent index")?);
                }
                if !attr.iter().all(|x| x.is_finite()) {
                    return Err("non-finite surface attribute".into());
                }
                self.uv.push(attr);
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
        let used: std::collections::HashSet<_> = self.maps().map(|(key, _)| key).collect();
        for image in doc.images() {
            for srgb in [true, false] {
                let key = (image.index(), srgb);
                if used.contains(&key) {
                    let data = gltf::image::Data::from_source(image.source(), base, buffers)?;
                    self.images.insert(key, Image::decode(data)?);
                }
            }
        }
        Ok(())
    }
    fn maps(&self) -> impl Iterator<Item = ((usize, bool), &Map)> {
        self.entries.values().flat_map(|m| {
            m.maps
                .iter()
                .enumerate()
                .filter_map(|(i, map)| Some(((map.image?, i == 0), map)))
        })
    }
    pub fn pbr(&self) -> bool {
        self.entries.values().any(|b| {
            b.metallic != 1.
                || b.roughness != 1.
                || b.maps[1].image.is_some()
                || b.maps[2].image.is_some()
        })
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
            .maps()
            .filter(|(_, m)| m.sampler.lod_max_clamp > 0.)
            .map(|(id, _)| id)
            .collect();
        let mut pyramids = [None, None];
        let mut views = HashMap::new();
        for (id, img) in self.images.drain() {
            let generate = mip_images.contains(&id) && img.width.max(img.height) > 1;
            views.insert(
                id,
                img.upload(d, q, generate, id.1, &mut pyramids[id.1 as usize]),
            );
        }
        for pyramid in pyramids.into_iter().flatten() {
            pyramid.submit(q);
        }
        let white = Image {
            width: 1,
            height: 1,
            rgba: vec![255; 4],
        }
        .upload(d, q, false, true, &mut None);
        let layout = pipeline.get_bind_group_layout(1);
        let blend_layout = blend.map(|p| p.get_bind_group_layout(1));
        let mut groups = HashMap::new();
        for (id, base) in self.entries {
            let transparent = base.mode == AlphaMode::Blend;
            let mut params = [0f32; 12];
            params[..4].copy_from_slice(&base.factor);
            params[4] = if base.mode == AlphaMode::Mask {
                base.cutoff
            } else {
                -1.
            };
            params[5] = if transparent { 1. } else { 0. };
            params[6] = base.metallic;
            params[7] = base.roughness;
            params[8] = base.strength;
            params[9] = if base.maps[1].image.is_some() { 1. } else { 0. };
            let factor = d.create_buffer_init(&util::BufferInitDescriptor {
                label: Some("baseColorFactor"),
                contents: bytemuck::cast_slice(&params),
                usage: BufferUsages::UNIFORM,
            });
            let samplers = base
                .maps
                .each_ref()
                .map(|map| d.create_sampler(&map.sampler));
            let mut bindings = vec![BindGroupEntry {
                binding: 0,
                resource: factor.as_entire_binding(),
            }];
            for (i, map) in base.maps.iter().enumerate() {
                let view = map.image.map_or(&white, |id| &views[&(id, i == 0)]);
                bindings.push(BindGroupEntry {
                    binding: (2 * i + 1) as u32,
                    resource: BindingResource::TextureView(view),
                });
                bindings.push(BindGroupEntry {
                    binding: (2 * i + 2) as u32,
                    resource: BindingResource::Sampler(&samplers[i]),
                });
            }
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
                        entries: &bindings,
                    }),
                ),
            );
        }
        self.uv
            .resize(self.runs.last().unwrap().0.end as usize, [0.; 10]);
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
            m.uv.iter().map(|a| [a[0], a[1]]).collect::<Vec<_>>(),
            [[0., 1.], [1., 1.], [1., 0.], [0., 1.], [1., 0.], [0., 0.]]
        );
        assert_eq!(m.images.len(), 1);
        assert_eq!(
            m.entries[&Some(0)].maps[0].sampler.address_mode_u,
            AddressMode::ClampToEdge
        );
        assert_eq!(
            m.entries[&Some(0)].maps[0].sampler.mag_filter,
            FilterMode::Nearest
        );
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

#[test]
fn data_channels_use_linear_light_and_their_own_uv_sets() {
    let scene = crate::model::load(Path::new("finishes.glb")).unwrap();
    assert_eq!(scene.normals.len(), scene.faces.len() * 3);
    assert!(
        scene
            .normals
            .iter()
            .all(|n| (n.length() - 1.).abs() < 0.0001)
    );
    let m = &scene.materials;
    assert!(m.pbr());
    assert!(m.images.contains_key(&(0, false)) && m.images.contains_key(&(1, false)));
    assert_eq!(m.entries[&Some(4)].strength, 0.65);
    let sample = m.uv[scene.nodes[5].faces.start * 3..]
        .iter()
        .find(|v| v[2] > 1.5)
        .unwrap();
    assert_eq!(&sample[..2], &[0., 0.]);
    assert_eq!(&sample[4..6], &[0., 0.]);
    let mut ramp = vec![0, 0, 0, 0, 255, 255, 255, 255];
    mips::append_small(&mut ramp, 2, 1, false);
    assert_eq!(&ramp[8..], &[128, 128, 128, 128]);
}

#[test]
#[ignore = "requires a GPU"]
fn roughness_and_normal_maps_change_only_their_own_surfaces() {
    use canto_canvas::{paint::Canvas, shader::Viewport3D, window::Gpu};
    let (g, _) = Gpu::new(&Instance::default(), None);
    let mut canvas = Canvas::new(&g);
    let target = Viewport3D::new(&g, &mut canvas, "finishes", [960, 540]).unwrap();
    let mut render = |disable: Option<usize>| {
        let mut scene = crate::model::load(Path::new("finishes.glb")).unwrap();
        if let Some(i) = disable {
            let m = scene.materials.entries.get_mut(&Some(i)).unwrap();
            match i {
                0 => m.roughness = 0.95,
                4 => m.strength = 0.,
                5 => m.maps[1].image = None,
                _ => unreachable!(),
            }
        }
        let mut viewer = crate::viewer::Viewer::new(&g.device, &g.queue, Viewport3D::FORMAT, scene);
        assert!(viewer.pbr);
        viewer.yaw = 0.;
        viewer.pitch = 0.;
        viewer.distance = 1.65;
        canvas.frame(&g, target.texture(), 1., |_, _| {});
        let mut encoder = g.device.create_command_encoder(&Default::default());
        viewer.draw(&g.device, &g.queue, &mut encoder, target.texture(), false);
        g.queue.submit([encoder.finish()]);
        target.read_rgba(&g).unwrap()
    };
    let baseline = render(None);
    for node in [0, 4, 5] {
        let changed = render(Some(node));
        let mut counts = [0; 6];
        for (i, (a, b)) in baseline
            .as_chunks::<4>()
            .0
            .iter()
            .zip(changed.as_chunks::<4>().0)
            .enumerate()
        {
            if a != b {
                let x = i % 960;
                let y = i / 960;
                counts
                    [usize::from(y >= 270) * 3 + usize::from(x >= 360) + usize::from(x >= 600)] +=
                    1;
            }
        }
        assert!(counts[node] > 1000, "{node} {counts:?}");
        counts[node] = 0;
        assert_eq!(counts, [0; 6]);
    }
}
