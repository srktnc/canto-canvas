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
    instances: u32,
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
        Self::build(
            gpu,
            format,
            tracks.len(),
            bytes.as_flattened().as_flattened(),
            include_str!("tracks.wgsl"),
        )
    }
    fn build(
        gpu: &Gpu,
        format: wgpu::TextureFormat,
        count: usize,
        bytes: &[u8],
        wgsl: &str,
    ) -> Result<Self, String> {
        let limits = gpu.device.limits();
        if count == 0
            || bytes.len() as u64
                > limits
                    .max_storage_buffer_binding_size
                    .min(limits.max_buffer_size)
            || limits.max_storage_buffers_per_shader_stage == 0
        {
            return Err("unsupported animation storage size".into());
        }
        let storage = gpu
            .device
            .create_buffer_init(&wgpu::util::BufferInitDescriptor {
                label: Some("Canto motion tracks"),
                contents: bytes,
                usage: wgpu::BufferUsages::STORAGE,
            });
        let module = gpu
            .device
            .create_shader_module(wgpu::ShaderModuleDescriptor {
                label: Some("Canto motion layer"),
                source: wgpu::ShaderSource::Wgsl(wgsl.into()),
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
            Geometry::MotionQuads,
        )?;
        Ok(Self {
            pass,
            instances: count as u32,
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
            (4, self.instances),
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

/// Immutable GPU-side CSS animation records. Only clock and viewport data
/// are uploaded per draw, regardless of the number of boxes.
pub struct KeyframeLayer(TrackLayer, f32);
impl KeyframeLayer {
    pub(crate) fn compile(
        gpu: &Gpu,
        format: wgpu::TextureFormat,
        records: &[[[f32; 4]; 11]],
    ) -> Result<Self, String> {
        let mut end = 0f32;
        for record in records {
            let [delay, duration, cycles, flags] = record[2];
            if cycles != 0. && flags as u32 & 16 == 0 {
                end = end.max(if cycles < 0. {
                    f32::INFINITY
                } else {
                    delay + duration * cycles
                });
            }
        }
        let bytes: Vec<_> = records
            .iter()
            .map(|r| r.map(|v| v.map(f32::to_le_bytes)))
            .collect();
        let data = bytes.as_flattened().as_flattened().as_flattened();
        TrackLayer::build(
            gpu,
            format,
            records.len(),
            data,
            include_str!("css-motion.wgsl"),
        )
        .map(|track| Self(track, end))
    }
    pub fn format(&self) -> wgpu::TextureFormat {
        self.0.pass.format
    }
    pub fn animating(&self, seconds: f32) -> bool {
        seconds < self.1
    }
    pub fn render(
        &self,
        gpu: &Gpu,
        target: &wgpu::Texture,
        seconds: f32,
        scale: f32,
    ) -> Result<(), String> {
        self.0.render(gpu, target, seconds, scale)
    }
}

#[test]
#[ignore = "requires a GPU"]
fn css_motion_samples_time_direction_and_alpha_on_device() {
    use crate::{snapshot::read_rgba, ui::Ui};
    let (gpu, _) = Gpu::new(&wgpu::Instance::default(), None);
    let mut canvas = Canvas::new(&gpu);
    let target = crate::shader::viewport(&gpu, &mut canvas, "motion", 160, 64).unwrap();
    let mut ui=Ui::parse("<Window><Box/></Window>","Box{width:20px;height:20px;background:red;animation:slide 1s ease-in-out 2 alternate forwards}
        @keyframes slide{from{transform:translateX(0px);opacity:1;background:red}
        to{transform:translateX(40px);opacity:0.5;background:blue}}").unwrap();
    ui.try_layout(80., 32.).unwrap();
    let layer = ui.gpu_keyframes(&gpu, target.format()).unwrap();
    for (t, x, want) in [
        (0., 20, [255, 0, 0, 255]),
        (0.5, 60, [96, 0, 96, 191]),
        (1., 100, [0, 0, 128, 128]),
        (1.5, 60, [96, 0, 96, 191]),
        (3., 20, [255, 0, 0, 255]),
    ] {
        layer.render(&gpu, &target, t, 2.).unwrap();
        let pixels = read_rgba(&gpu, &target).unwrap();
        let start = (20 * 160 + x) * 4;
        assert!(
            pixels[start..start + 4]
                .iter()
                .zip(want)
                .all(|(a, b)| a.abs_diff(b) <= 1),
            "time {t}: {:?}",
            &pixels[start..start + 4]
        );
        assert_eq!(pixels[(160 * 21 - 2) * 4 + 3], 0);
    }
    ui.set_reduced_motion(true);
    assert!(ui.gpu_keyframes(&gpu, target.format()).is_err());
    assert!(ui.drain_animation_events().next().is_none());
}

#[test]
#[ignore = "requires a GPU"]
fn instanced_steps_preserve_per_box_timing_and_gaps() {
    use crate::{snapshot::read_rgba, ui::Ui};
    let (gpu, _) = Gpu::new(&wgpu::Instance::default(), None);
    let mut canvas = Canvas::new(&gpu);
    let target = crate::shader::viewport(&gpu, &mut canvas, "steps", 80, 24).unwrap();
    let mut ui = Ui::parse(
        "<Window><A/><B/><C/><D/></Window>",
        "
        Window{flex-direction:row;gap:4px}
        A,B,C,D{width:16px;height:16px;background:white;animation:fade 1s steps(2,end) forwards}
        B{animation-timing-function:steps(2,start)}
        C{animation-timing-function:steps(2,jump-both)}
        D{animation-timing-function:steps(2,jump-none)}
        @keyframes fade{from{opacity:0}to{opacity:1}}",
    )
    .unwrap();
    ui.try_layout(80., 24.).unwrap();
    let layer = ui.gpu_keyframes(&gpu, target.format()).unwrap();
    for (t, expected) in [
        (0., [0, 128, 85, 0]),
        (0.5, [128, 255, 170, 255]),
        (1., [255; 4]),
    ] {
        layer.render(&gpu, &target, t, 1.).unwrap();
        let pixels = read_rgba(&gpu, &target).unwrap();
        for (i, a) in expected.into_iter().enumerate() {
            let alpha = |x: usize| pixels[(8 * 80 + i * 20 + x) * 4 + 3];
            assert!(alpha(8).abs_diff(a) <= 1, "box {i} at {t}: {}", alpha(8));
            assert_eq!(alpha(18), 0);
        }
    }
}
