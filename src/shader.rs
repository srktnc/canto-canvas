//! Custom WGSL fragment effects. Declare `fn shade(uv: vec2f) -> vec4f`
//! returning straight RGBA. The top left is (0, 0). Effects may read
//! `frame.resolution`, `frame.time`, `frame.scale`, `frame.pointer` and
//! `frame.controls`. Pass trusted WGSL supplied by the application.

mod tracks;
use crate::{paint::Canvas, window::Gpu};
use femtovg::{ImageFlags, ImageInfo, PixelFormat};
pub use tracks::{Track, TrackLayer};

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
    uniforms: wgpu::Buffer,
    group: wgpu::BindGroup,
}

impl Shader {
    /// Compile once per output format. Compilation and pipeline errors are recoverable.
    pub fn new(gpu: &Gpu, wgsl: &str, format: wgpu::TextureFormat) -> Result<Self, String> {
        let device = &gpu.device;
        let scope = device.push_error_scope(wgpu::ErrorFilter::Validation);
        let module = device.create_shader_module(wgpu::ShaderModuleDescriptor {
            label: Some("Canto effect"),
            source: wgpu::ShaderSource::Wgsl(format!("{wgsl}\n{ENTRY}").into()),
        });
        if let Some(error) = pollster::block_on(scope.pop()) {
            return Err(error.to_string());
        }

        // Declare this binding explicitly so a shader with no uniforms also works.
        let layout = device.create_bind_group_layout(&wgpu::BindGroupLayoutDescriptor {
            label: Some("Canto frame data"),
            entries: &[wgpu::BindGroupLayoutEntry {
                binding: 0,
                visibility: wgpu::ShaderStages::FRAGMENT,
                ty: wgpu::BindingType::Buffer {
                    ty: wgpu::BufferBindingType::Uniform,
                    has_dynamic_offset: false,
                    min_binding_size: wgpu::BufferSize::new(32),
                },
                count: None,
            }],
        });
        let pipeline_layout = device.create_pipeline_layout(&wgpu::PipelineLayoutDescriptor {
            label: None,
            bind_group_layouts: &[Some(&layout)],
            immediate_size: 0,
        });
        Self::pipeline(gpu, format, &module, Some(&pipeline_layout), &[], false)
    }

    fn pipeline(
        gpu: &Gpu,
        format: wgpu::TextureFormat,
        module: &wgpu::ShaderModule,
        layout: Option<&wgpu::PipelineLayout>,
        extra: &[wgpu::BindGroupEntry<'_>],
        blend: bool,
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
                    blend: blend.then_some(wgpu::BlendState::PREMULTIPLIED_ALPHA_BLENDING),
                    write_mask: wgpu::ColorWrites::ALL,
                })],
                compilation_options: Default::default(),
            }),
            primitive: Default::default(),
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
            uniforms,
            group,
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
        let limit = gpu.device.limits().max_texture_dimension_2d;
        if self.format != wgpu::TextureFormat::Rgba8Unorm {
            return Err("CSS shader images require Rgba8Unorm".into());
        }
        if width == 0
            || height == 0
            || width > limit
            || height > limit
            || u64::from(width) * u64::from(height) > 16_777_216
        {
            return Err("invalid shader image dimensions".into());
        }
        if canvas.image(name).is_some() {
            return Err(format!("image already registered: {name}"));
        }
        let target = gpu.device.create_texture(&wgpu::TextureDescriptor {
            label: Some(name),
            size: wgpu::Extent3d {
                width,
                height,
                depth_or_array_layers: 1,
            },
            mip_level_count: 1,
            sample_count: 1,
            dimension: wgpu::TextureDimension::D2,
            format: self.format,
            usage: wgpu::TextureUsages::RENDER_ATTACHMENT | wgpu::TextureUsages::TEXTURE_BINDING,
            view_formats: &[],
            texture_binding_view_dimension: None,
        });
        let info = ImageInfo::new(
            ImageFlags::empty(),
            width as usize,
            height as usize,
            PixelFormat::Rgba8,
        );
        let id = canvas
            .vg
            .create_image_from_native_texture(target.clone(), info)
            .map_err(|e| e.to_string())?;
        canvas.register_image(name, id);
        Ok(target)
    }

    /// Replace the contents of an image or swapchain texture in one GPU pass.
    pub fn render(&self, gpu: &Gpu, target: &wgpu::Texture, p: ShaderParams) -> Result<(), String> {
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
        self.draw(gpu, target, fields, 3, wgpu::Color::TRANSPARENT)
    }
    fn draw(
        &self,
        gpu: &Gpu,
        target: &wgpu::Texture,
        fields: [f32; 8],
        vertices: u32,
        clear: wgpu::Color,
    ) -> Result<(), String> {
        if target.format() != self.format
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
        let bytes = fields.map(f32::to_le_bytes);
        gpu.queue
            .write_buffer(&self.uniforms, 0, bytes.as_flattened());
        let mut encoder = gpu.device.create_command_encoder(&Default::default());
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
            pass.set_pipeline(&self.pipeline);
            pass.set_bind_group(0, &self.group, &[]);
            pass.draw(0..vertices, 0..1);
        }
        gpu.queue.submit([encoder.finish()]);
        Ok(())
    }
}

/// A UI render target projected onto a single textured plane. This pass
/// affects pixels only. Input routing remains in unprojected UI coordinates.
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
                source: wgpu::ShaderSource::Wgsl(include_str!("shader/plane.wgsl").into()),
            });
        let sampler = gpu.device.create_sampler(&wgpu::SamplerDescriptor {
            mag_filter: wgpu::FilterMode::Linear,
            min_filter: wgpu::FilterMode::Linear,
            ..Default::default()
        });
        let pass = Shader::pipeline(
            gpu,
            target.format(),
            &module,
            None,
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
            false,
        )?;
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
        self.pass.draw(gpu, target, fields, 6, camera.clear)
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
