//! Custom WGSL fragment effects. Declare `fn shade(uv: vec2f) -> vec4f`
//! returning straight RGBA. The top left is (0, 0). Effects may read
//! `frame.resolution`, `frame.time`, `frame.scale`, `frame.pointer` and
//! `frame.controls`. Pass trusted WGSL supplied by the application.

mod material;
mod plane_map;
pub use plane_map::{MappedPlane, PlaneMap};
mod tracks;
mod viewport3d;
use canto_gpu::Gpu;
use canto_paint::Canvas;
pub use material::{LIQUID, MESH, upload_rgba, viewport};
pub use viewport3d::Viewport3D;

pub use tracks::{KeyframeLayer, Track, TrackLayer};

const ENTRY: &str = r#"
struct CantoFrame {
    resolution: vec2f,
    time: f32,
    scale: f32,
    pointer: vec2f,
    controls: vec2f,
}
@group(0) @binding(0) var<uniform> frame: CantoFrame;

@vertex fn canto_vertex(@builtin(vertex_index) i: u32) -> @builtin(position) vec4f {
    let x = f32((i << 1u) & 2u);
    let y = f32(i & 2u);
    return vec4f(vec2f(x, y) * 2.0 - 1.0, 0.0, 1.0);
}
@fragment fn canto_fragment(@builtin(position) p: vec4f) -> @location(0) vec4f {
    return shade(p.xy / frame.resolution);
}
"#;

/// Per-frame values independent of the render target's physical dimensions.
#[derive(Clone, Copy, Debug)]
pub struct ShaderParams {
    /// Elapsed seconds.
    pub time: f32,
    /// Physical pixels per logical pixel.
    pub scale: f32,
    /// Normalized cursor coordinates, relative to the effect.
    pub pointer: [f32; 2],
    /// Two user-defined controls.
    pub controls: [f32; 2],
}
impl Default for ShaderParams {
    fn default() -> Self {
        Self {
            time: 0.,
            scale: 1.,
            pointer: [0.5; 2],
            controls: [0.; 2],
        }
    }
}

pub struct Shader {
    format: wgpu::TextureFormat,
    pipeline: wgpu::RenderPipeline,
    draw_bundle: std::sync::OnceLock<((u32, u32), wgpu::RenderBundle)>,
    uniforms: wgpu::Buffer,
    group: wgpu::BindGroup,
    source: Option<wgpu::Texture>,
}

#[derive(Clone, Copy)]
enum Geometry {
    Triangles,
    // One independent strip per animated box with premultiplied compositing.
    MotionQuads,
}
impl Shader {
    /// Compile once per output format. Compilation and pipeline errors are recoverable.
    pub fn new(gpu: &Gpu, wgsl: &str, format: wgpu::TextureFormat) -> Result<Self, String> {
        Self::compile(gpu, wgsl, format, None)
    }
    /// Compile a material with a sampled input. The input can be a retained
    /// viewport, a video frame, or the output of another shader.
    pub fn sampled(
        gpu: &Gpu,
        wgsl: &str,
        format: wgpu::TextureFormat,
        source: &wgpu::Texture,
    ) -> Result<Self, String> {
        Self::validate_source(source)?;
        Self::compile(gpu, wgsl, format, Some(source))
    }
    fn validate_source(source: &wgpu::Texture) -> Result<(), String> {
        if !matches!(
            source.format(),
            wgpu::TextureFormat::Rgba8Unorm | wgpu::TextureFormat::Rgba16Float
        ) || !source
            .usage()
            .contains(wgpu::TextureUsages::TEXTURE_BINDING)
            || source.dimension() != wgpu::TextureDimension::D2
            || source.depth_or_array_layers() != 1
            || source.sample_count() != 1
        {
            return Err("expected a sampleable RGBA8 or RGBA16Float 2D texture".into());
        }
        Ok(())
    }
    /// Replace a trusted material atomically. A failed reload leaves the last
    /// valid pipeline and its source binding intact.
    pub fn reload(&mut self, gpu: &Gpu, wgsl: &str) -> Result<(), String> {
        *self = Self::compile(gpu, wgsl, self.format, self.source.as_ref())?;
        Ok(())
    }
    fn compile(
        gpu: &Gpu,
        wgsl: &str,
        format: wgpu::TextureFormat,
        source: Option<&wgpu::Texture>,
    ) -> Result<Self, String> {
        let bindings = if source.is_some() {
            material::BINDINGS
        } else {
            ""
        };
        let device = &gpu.device;
        let scope = device.push_error_scope(wgpu::ErrorFilter::Validation);
        let module = device.create_shader_module(wgpu::ShaderModuleDescriptor {
            label: Some("Canto effect"),
            source: wgpu::ShaderSource::Wgsl(format!("{wgsl}\n{bindings}\n{ENTRY}").into()),
        });
        if let Some(error) = pollster::block_on(scope.pop()) {
            return Err(error.to_string());
        }

        // Declare this binding explicitly so a shader with no uniforms also works.
        let mut entries = vec![wgpu::BindGroupLayoutEntry {
            binding: 0,
            visibility: wgpu::ShaderStages::FRAGMENT,
            ty: wgpu::BindingType::Buffer {
                ty: wgpu::BufferBindingType::Uniform,
                has_dynamic_offset: false,
                min_binding_size: wgpu::BufferSize::new(32),
            },
            count: None,
        }];
        if source.is_some() {
            entries.extend([
                wgpu::BindGroupLayoutEntry {
                    binding: 1,
                    visibility: wgpu::ShaderStages::FRAGMENT,
                    ty: wgpu::BindingType::Texture {
                        sample_type: wgpu::TextureSampleType::Float { filterable: true },
                        view_dimension: wgpu::TextureViewDimension::D2,
                        multisampled: false,
                    },
                    count: None,
                },
                wgpu::BindGroupLayoutEntry {
                    binding: 2,
                    visibility: wgpu::ShaderStages::FRAGMENT,
                    ty: wgpu::BindingType::Sampler(wgpu::SamplerBindingType::Filtering),
                    count: None,
                },
            ]);
        }
        let layout = device.create_bind_group_layout(&wgpu::BindGroupLayoutDescriptor {
            label: Some("Canto frame data"),
            entries: &entries,
        });
        let pipeline_layout = device.create_pipeline_layout(&wgpu::PipelineLayoutDescriptor {
            label: None,
            bind_group_layouts: &[Some(&layout)],
            immediate_size: 0,
        });
        if let Some(source) = source {
            let mut pass = Self::with_source(gpu, format, &module, Some(&pipeline_layout), source)?;
            pass.source = Some(source.clone());
            Ok(pass)
        } else {
            Self::pipeline(
                gpu,
                format,
                &module,
                Some(&pipeline_layout),
                &[],
                Geometry::Triangles,
            )
        }
    }

    fn with_source(
        gpu: &Gpu,
        format: wgpu::TextureFormat,
        module: &wgpu::ShaderModule,
        layout: Option<&wgpu::PipelineLayout>,
        source: &wgpu::Texture,
    ) -> Result<Self, String> {
        let sampler = gpu.device.create_sampler(&wgpu::SamplerDescriptor {
            mag_filter: wgpu::FilterMode::Linear,
            min_filter: wgpu::FilterMode::Linear,
            ..Default::default()
        });
        Self::pipeline(
            gpu,
            format,
            module,
            layout,
            &[
                wgpu::BindGroupEntry {
                    binding: 1,
                    resource: wgpu::BindingResource::TextureView(
                        &source.create_view(&Default::default()),
                    ),
                },
                wgpu::BindGroupEntry {
                    binding: 2,
                    resource: wgpu::BindingResource::Sampler(&sampler),
                },
            ],
            Geometry::Triangles,
        )
    }
    fn pipeline(
        gpu: &Gpu,
        format: wgpu::TextureFormat,
        module: &wgpu::ShaderModule,
        layout: Option<&wgpu::PipelineLayout>,
        extra: &[wgpu::BindGroupEntry<'_>],
        geometry: Geometry,
    ) -> Result<Self, String> {
        let device = &gpu.device;
        let scope = device.push_error_scope(wgpu::ErrorFilter::Validation);
        let pipeline = device.create_render_pipeline(&wgpu::RenderPipelineDescriptor {
            label: Some("Canto effect"),
            layout,
            vertex: wgpu::VertexState {
                module,
                entry_point: Some("canto_vertex"),
                buffers: &[],
                compilation_options: Default::default(),
            },
            fragment: Some(wgpu::FragmentState {
                module,
                entry_point: Some("canto_fragment"),
                targets: &[Some(wgpu::ColorTargetState {
                    format,
                    blend: matches!(geometry, Geometry::MotionQuads)
                        .then_some(wgpu::BlendState::PREMULTIPLIED_ALPHA_BLENDING),
                    write_mask: wgpu::ColorWrites::ALL,
                })],
                compilation_options: Default::default(),
            }),
            primitive: wgpu::PrimitiveState {
                topology: match geometry {
                    Geometry::Triangles => wgpu::PrimitiveTopology::TriangleList,
                    Geometry::MotionQuads => wgpu::PrimitiveTopology::TriangleStrip,
                },
                ..Default::default()
            },
            depth_stencil: None,
            multisample: Default::default(),
            multiview_mask: None,
            cache: None,
        });
        if let Some(error) = pollster::block_on(scope.pop()) {
            return Err(error.to_string());
        }
        let uniforms = device.create_buffer(&wgpu::BufferDescriptor {
            label: Some("Canto frame"),
            size: 32,
            usage: wgpu::BufferUsages::UNIFORM | wgpu::BufferUsages::COPY_DST,
            mapped_at_creation: false,
        });
        let mut entries = vec![wgpu::BindGroupEntry {
            binding: 0,
            resource: uniforms.as_entire_binding(),
        }];
        entries.extend_from_slice(extra);
        let group = device.create_bind_group(&wgpu::BindGroupDescriptor {
            label: None,
            layout: &pipeline.get_bind_group_layout(0),
            entries: &entries,
        });
        Ok(Self {
            format,
            pipeline,
            draw_bundle: Default::default(),
            uniforms,
            group,
            source: None,
        })
    }

    /// Create a reusable RGBA8 target visible to CSS as `url("name")`.
    /// Keep the returned texture and render into it before drawing the UI.
    pub fn image(
        &self,
        gpu: &Gpu,
        canvas: &mut Canvas,
        name: &str,
        width: u32,
        height: u32,
    ) -> Result<wgpu::Texture, String> {
        if self.format != wgpu::TextureFormat::Rgba8Unorm {
            return Err("CSS shader images require Rgba8Unorm".into());
        }
        viewport(gpu, canvas, name, width, height)
    }

    /// Replace the contents of an image or swapchain texture in one GPU pass.
    pub fn render(&self, gpu: &Gpu, target: &wgpu::Texture, p: ShaderParams) -> Result<(), String> {
        let fields = Self::fields(target, p)?;
        self.draw(gpu, target, fields, (3, 1), wgpu::Color::TRANSPARENT)
    }
    fn fields(target: &wgpu::Texture, p: ShaderParams) -> Result<[f32; 8], String> {
        let fields = [
            target.width() as f32,
            target.height() as f32,
            p.time,
            p.scale,
            p.pointer[0],
            p.pointer[1],
            p.controls[0],
            p.controls[1],
        ];
        if fields.iter().any(|v| !v.is_finite()) || p.scale <= 0. {
            return Err("invalid shader parameters".into());
        }
        Ok(fields)
    }
    fn draw(
        &self,
        gpu: &Gpu,
        target: &wgpu::Texture,
        fields: [f32; 8],
        (vertices, instances): (u32, u32),
        clear: wgpu::Color,
    ) -> Result<(), String> {
        self.validate_target(target)?;
        let mut encoder = gpu.device.create_command_encoder(&Default::default());
        self.encode(
            gpu,
            &mut encoder,
            target,
            fields,
            (vertices, instances),
            clear,
        );
        gpu.queue.submit([encoder.finish()]);
        Ok(())
    }

    fn validate_target(&self, target: &wgpu::Texture) -> Result<(), String> {
        if self.source.as_ref() == Some(target)
            || target.format() != self.format
            || target.dimension() != wgpu::TextureDimension::D2
            || target.depth_or_array_layers() != 1
            || target.sample_count() != 1
            || target.mip_level_count() != 1
            || !target
                .usage()
                .contains(wgpu::TextureUsages::RENDER_ATTACHMENT)
        {
            return Err("incompatible shader target".into());
        }
        Ok(())
    }

    fn encode(
        &self,
        gpu: &Gpu,
        encoder: &mut wgpu::CommandEncoder,
        target: &wgpu::Texture,
        fields: [f32; 8],
        (vertices, instances): (u32, u32),
        clear: wgpu::Color,
    ) {
        let bytes = fields.map(f32::to_le_bytes);
        gpu.queue
            .write_buffer(&self.uniforms, 0, bytes.as_flattened());
        {
            let mut pass = encoder.begin_render_pass(&wgpu::RenderPassDescriptor {
                label: Some("Canto effect"),
                color_attachments: &[Some(wgpu::RenderPassColorAttachment {
                    view: &target.create_view(&Default::default()),
                    depth_slice: None,
                    resolve_target: None,
                    ops: wgpu::Operations {
                        load: wgpu::LoadOp::Clear(clear),
                        store: wgpu::StoreOp::Store,
                    },
                })],
                ..Default::default()
            });
            // Bundles bind the persistent uniform buffer, never its contents.
            let shape = (vertices, instances);
            let (recorded, bundle) = self.draw_bundle.get_or_init(|| {
                let mut b =
                    gpu.device
                        .create_render_bundle_encoder(&wgpu::RenderBundleEncoderDescriptor {
                            label: Some("Canto shader pass"),
                            color_formats: &[Some(self.format)],
                            depth_stencil: None,
                            sample_count: 1,
                            multiview: None,
                        });
                b.set_pipeline(&self.pipeline);
                b.set_bind_group(0, &self.group, &[]);
                b.draw(0..vertices, 0..instances);
                (shape, b.finish(&Default::default()))
            });
            if *recorded == shape {
                pass.execute_bundles(std::iter::once(bundle));
            } else {
                pass.set_pipeline(&self.pipeline);
                pass.set_bind_group(0, &self.group, &[]);
                pass.draw(0..vertices, 0..instances);
            }
        }
    }

    /// Record an ordered set of materials in one submission. A subsequent stage
    /// may sample an earlier output. Each shader owns one uniform buffer, so
    /// instantiate a distinct shader for each stage. Validate before writing.
    pub fn render_chain(
        gpu: &Gpu,
        stages: &[(&Self, &wgpu::Texture, ShaderParams)],
    ) -> Result<(), String> {
        if stages.is_empty() {
            return Ok(());
        }
        for (i, &(shader, target, params)) in stages.iter().enumerate() {
            if stages[..i]
                .iter()
                .any(|(prior, _, _)| std::ptr::eq(*prior, shader))
            {
                return Err("each material stage needs its own uniform buffer".into());
            }
            shader.validate_target(target)?;
            Self::fields(target, params)?;
        }
        let mut encoder = gpu.device.create_command_encoder(&Default::default());
        for &(shader, target, params) in stages {
            shader.encode(
                gpu,
                &mut encoder,
                target,
                Self::fields(target, params)?,
                (3, 1),
                wgpu::Color::TRANSPARENT,
            );
        }
        gpu.queue.submit([encoder.finish()]);
        Ok(())
    }
}

/// A UI render target projected onto a single textured plane. This pass
/// affects pixels only. Use Camera::unproject to route input to the source.
pub struct ProjectedPlane {
    pass: Shader,
    source: wgpu::Texture,
}

/// Rotation in radians and perspective lengths in physical pixels.
#[derive(Clone, Copy, Debug)]
pub struct Camera {
    pub rotation: [f32; 2],
    pub focal: f32,
    pub depth: f32,
    pub scale: f32,
    pub clear: wgpu::Color,
}
impl Camera {
    /// Map output pixels to source pixels using the current plane projection.
    /// Returns None outside either surface, behind the camera, or edge-on.
    pub fn unproject(self, size: [u32; 2], point: [f32; 2]) -> Option<[f32; 2]> {
        let [w, h] = size.map(|n| n as f32);
        let [px, py] = point;
        if !(0. <= px
            && px < w
            && 0. <= py
            && py < h
            && self.scale > 0.
            && self.scale.is_finite()
            && self.focal > 0.
            && self.focal.is_finite())
        {
            return None;
        }
        let (sx, cx) = self.rotation[0].sin_cos();
        let (sy, cy) = self.rotation[1].sin_cos();
        if (cx * cy).abs() < 1e-6 {
            return None;
        }
        let (u, v) = (px - w * 0.5, py - h * 0.5);
        // Solve the two homogeneous plane equations from plane.wgsl.
        let a = cy - u * sy / self.focal;
        let b = sx * (sy + u * cy / self.focal);
        let c = -v * sy / self.focal;
        let d = cx + v * sx * cy / self.focal;
        let det = a * d - b * c;
        if det.abs() < 1e-6 {
            return None;
        }
        let k = (1. - self.depth / self.focal) / det;
        let x = (u * d - v * b) * k;
        let y = (v * a - u * c) * k;
        if 1. - (y * sx * cy - x * sy + self.depth) / self.focal <= 0. {
            return None;
        }
        let (x, y) = (x / self.scale + w * 0.5, y / self.scale + h * 0.5);
        (x >= 0. && x < w && y >= 0. && y < h).then_some([x, y])
    }
}
impl ProjectedPlane {
    /// Recreate if the output texture changes dimensions or format.
    pub fn new(gpu: &Gpu, target: &wgpu::Texture) -> Result<Self, String> {
        let source = gpu.device.create_texture(&wgpu::TextureDescriptor {
            label: Some("Canto offscreen plane"),
            size: target.size(),
            mip_level_count: 1,
            sample_count: 1,
            dimension: wgpu::TextureDimension::D2,
            format: wgpu::TextureFormat::Rgba8Unorm,
            usage: wgpu::TextureUsages::RENDER_ATTACHMENT
                | wgpu::TextureUsages::TEXTURE_BINDING
                | wgpu::TextureUsages::COPY_SRC
                | wgpu::TextureUsages::COPY_DST,
            view_formats: &[],
            texture_binding_view_dimension: None,
        });
        let module = gpu
            .device
            .create_shader_module(wgpu::ShaderModuleDescriptor {
                label: Some("Canto projection"),
                source: wgpu::ShaderSource::Wgsl(include_str!("plane.wgsl").into()),
            });
        let pass = Shader::with_source(gpu, target.format(), &module, None, &source)?;
        Ok(Self { pass, source })
    }
    /// Draw a frame into this texture before projecting it.
    pub fn source(&self) -> &wgpu::Texture {
        &self.source
    }
    pub fn render(&self, gpu: &Gpu, target: &wgpu::Texture, camera: Camera) -> Result<(), String> {
        let fields = [
            target.width() as f32,
            target.height() as f32,
            camera.rotation[0],
            camera.rotation[1],
            camera.focal,
            camera.depth,
            camera.scale,
            0.,
        ];
        if fields.iter().any(|v| !v.is_finite())
            || camera.focal <= 0.
            || camera.scale <= 0.
            || target.size() != self.source.size()
            || *target == self.source
        {
            return Err("invalid projection parameters or target".into());
        }
        self.pass.draw(gpu, target, fields, (6, 1), camera.clear)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    #[ignore = "requires a GPU adapter"]
    fn reject_bad_wgsl_and_reuse_native_image() {
        let (gpu, _) = Gpu::new(&wgpu::Instance::default(), None);
        let format = wgpu::TextureFormat::Rgba8Unorm;
        assert!(Shader::new(&gpu, "fn broken(", format).is_err());
        let shader = Shader::new(
            &gpu,
            "fn shade(uv:vec2f)->vec4f{return vec4f(uv,0.,1.);}",
            format,
        )
        .unwrap();
        let mut canvas = Canvas::new(&gpu);
        let target = shader.image(&gpu, &mut canvas, "art", 32, 32).unwrap();
        assert!(canvas.image("art").is_some());
        assert!(shader.image(&gpu, &mut canvas, "art", 32, 32).is_err());
        for time in [0., 1.] {
            shader
                .render(
                    &gpu,
                    &target,
                    ShaderParams {
                        time,
                        ..Default::default()
                    },
                )
                .unwrap();
        }
        gpu.device
            .poll(wgpu::PollType::wait_indefinitely())
            .unwrap();
    }
}

#[cfg(not(any(target_arch = "wasm32", target_os = "ios", target_os = "android")))]
mod video;
#[cfg(not(any(target_arch = "wasm32", target_os = "ios", target_os = "android")))]
pub use video::Video;

#[test]
#[ignore = "requires a GPU"]
fn inverse_projection_matches_shader_pixels() {
    let (gpu, _) = Gpu::new(&wgpu::Instance::default(), None);
    let mut canvas = Canvas::new(&gpu);
    let target = viewport(&gpu, &mut canvas, "mapped", 240, 160).unwrap();
    let plane = ProjectedPlane::new(&gpu, &target).unwrap();
    let shader = Shader::new(
        &gpu,
        "fn shade(uv:vec2f)->vec4f{return vec4f(uv,0.,1.);}",
        plane.source().format(),
    )
    .unwrap();
    shader
        .render(&gpu, plane.source(), ShaderParams::default())
        .unwrap();
    let camera = Camera {
        rotation: [0.41, -0.62],
        focal: 380.,
        depth: -40.,
        scale: 0.85,
        clear: wgpu::Color::TRANSPARENT,
    };
    plane.render(&gpu, &target, camera).unwrap();
    let bytes = canto_gpu::read_rgba(&gpu, &target).unwrap();
    for (x, y) in [(80, 58), (118, 79), (159, 97)] {
        let [u, v] = camera
            .unproject([240, 160], [x as f32 + 0.5, y as f32 + 0.5])
            .unwrap();
        let j = 4 * (240 * y + x);
        for (actual, expected) in [(bytes[j], u / 240.), (bytes[j + 1], v / 160.)] {
            assert!(
                (actual as f32 / 255. - expected).abs() < 0.01,
                "{actual} vs {expected}"
            );
        }
    }
    assert_eq!(camera.unproject([240, 160], [0., 0.]), None);
    for rotation in [[std::f32::consts::FRAC_PI_2, 0.], [0., f32::NAN]] {
        assert_eq!(
            Camera { rotation, ..camera }.unproject([240, 160], [120., 80.]),
            None
        );
    }
}

#[test]
#[ignore = "requires a GPU"]
fn material_chain_orders_stages_and_validates_before_writing() {
    let (gpu, _) = Gpu::new(&wgpu::Instance::default(), None);
    let mut c = Canvas::new(&gpu);
    let a = viewport(&gpu, &mut c, "a", 8, 8).unwrap();
    let b = viewport(&gpu, &mut c, "b", 8, 8).unwrap();
    let one = Shader::new(
        &gpu,
        "fn shade(uv:vec2f)->vec4f{return vec4f(frame.controls.x,0.,0.,1.);}",
        a.format(),
    )
    .unwrap();
    let two = Shader::sampled(
        &gpu,
        "fn shade(uv:vec2f)->vec4f{return sample_source(uv)+vec4f(0.,frame.controls.x,0.,0.);}",
        a.format(),
        &a,
    )
    .unwrap();
    let p = |n| ShaderParams {
        controls: [n, 0.],
        ..Default::default()
    };
    Shader::render_chain(&gpu, &[(&one, &a, p(1.)), (&two, &b, p(0.5))]).unwrap();
    let read = |texture| canto_gpu::read_rgba(&gpu, texture).unwrap();
    assert_eq!(&read(&b)[..4], &[255, 128, 0, 255]);
    assert!(Shader::render_chain(&gpu, &[(&one, &a, p(0.)), (&two, &a, p(0.))]).is_err());
    assert!(Shader::render_chain(&gpu, &[(&one, &a, p(0.)), (&one, &b, p(0.))]).is_err());
    assert_eq!(read(&a)[0], 255);
}
