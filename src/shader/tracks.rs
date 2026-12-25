use super::*;
use crate::paint::{Color, Rect};
use wgpu::util::DeviceExt;

/// A GPU-evaluated, repeating eased round trip between two logical rectangles.
#[derive(Clone, Copy)]
pub struct Track {
    pub from: Rect,
    pub to: Rect,
    pub fill: Color,
    /// Time in seconds until motion starts. Negative values pre-roll a track.
    pub delay: f32,
    /// Seconds from one endpoint to the other.
    pub duration: f32,
    pub radius: f32,
}
impl Track {
    fn words(&self) -> Result<[f32; 16], String> {
        let a = self.from;
        let b = self.to;
        let c = self.fill;
        let v = [
            a.x,
            a.y,
            a.w,
            a.h,
            b.x,
            b.y,
            b.w,
            b.h,
            c.r,
            c.g,
            c.b,
            c.a,
            self.delay,
            self.duration,
            self.radius,
            0.,
        ];
        if v.iter().any(|n| !n.is_finite())
            || self.duration <= 0.
            || self.radius < 0.
            || a.w.min(a.h).min(b.w).min(b.h) < 0.
        {
            return Err("invalid track geometry or duration".into());
        }
        Ok(v)
    }
}

/// Separate GPU layer for procedural motion. Track storage is immutable until
/// the host creates another layer. Each frame uploads 32 bytes of clock data.
pub struct TrackLayer {
    pass: Shader,
    vertices: u32,
}
impl TrackLayer {
    pub fn new(gpu: &Gpu, format: wgpu::TextureFormat, tracks: &[Track]) -> Result<Self, String> {
        let limit = gpu.device.limits();
        if tracks.is_empty()
            || tracks.len() as u64 > limit.max_storage_buffer_binding_size / 64
            || limit.max_storage_buffers_per_shader_stage == 0
        {
            return Err("unsupported track count".into());
        }
        let bytes = tracks
            .iter()
            .map(|t| Ok(t.words()?.map(f32::to_le_bytes)))
            .collect::<Result<Vec<_>, String>>()?;
        let storage = gpu
            .device
            .create_buffer_init(&wgpu::util::BufferInitDescriptor {
                label: Some("Canto motion tracks"),
                contents: bytes.as_flattened().as_flattened(),
                usage: wgpu::BufferUsages::STORAGE,
            });
        let module = gpu
            .device
            .create_shader_module(wgpu::ShaderModuleDescriptor {
                label: Some("Canto motion layer"),
                source: wgpu::ShaderSource::Wgsl(include_str!("tracks.wgsl").into()),
            });
        let pass = Shader::pipeline(
            gpu,
            format,
            &module,
            None,
            &[wgpu::BindGroupEntry {
                binding: 1,
                resource: storage.as_entire_binding(),
            }],
            true,
        )?;
        Ok(Self {
            pass,
            vertices: tracks.len() as u32 * 6,
        })
    }
    pub fn render(
        &self,
        gpu: &Gpu,
        target: &wgpu::Texture,
        seconds: f32,
        scale: f32,
    ) -> Result<(), String> {
        if !seconds.is_finite() || !scale.is_finite() || scale <= 0. {
            return Err("invalid time or scale".into());
        }
        self.pass.draw(
            gpu,
            target,
            [
                target.width() as f32,
                target.height() as f32,
                seconds,
                scale,
                0.,
                0.,
                0.,
                0.,
            ],
            self.vertices,
            wgpu::Color::TRANSPARENT,
        )
    }
}
#[test]
fn reject_degenerate_track() {
    let t = Track {
        from: Rect::default(),
        to: Rect::default(),
        fill: Color::white(),
        delay: 0.,
        duration: 0.,
        radius: 0.,
    };
    assert!(t.words().is_err());
}

#[test]
#[ignore = "requires a GPU"]
fn gpu_track_reaches_both_endpoints() {
    let (gpu, _) = Gpu::new(&wgpu::Instance::default(), None);
    let target = gpu.device.create_texture(&wgpu::TextureDescriptor {
        label: Some("Track test"),
        size: wgpu::Extent3d {
            width: 64,
            height: 32,
            depth_or_array_layers: 1,
        },
        format: wgpu::TextureFormat::Rgba8Unorm,
        dimension: wgpu::TextureDimension::D2,
        texture_binding_view_dimension: None,
        mip_level_count: 1,
        sample_count: 1,
        usage: wgpu::TextureUsages::RENDER_ATTACHMENT | wgpu::TextureUsages::COPY_SRC,
        view_formats: &[],
    });
    let track = Track {
        from: Rect::new(0., 0., 16., 16.),
        to: Rect::new(32., 0., 16., 16.),
        fill: Color::white(),
        delay: 0.,
        duration: 1.,
        radius: 4.,
    };
    let layer = TrackLayer::new(&gpu, target.format(), &[track]).unwrap();
    for (time, x) in [(0., 8), (0.5, 24), (1., 40), (2., 8)] {
        layer.render(&gpu, &target, time, 1.).unwrap();
        let pixels = crate::snapshot::read_rgba(&gpu, &target).unwrap();
        for center in [8, 24, 40] {
            assert_eq!(
                pixels[(8 * 64 + center) * 4 + 3],
                if center == x { 255 } else { 0 }
            )
        }
    }
}
