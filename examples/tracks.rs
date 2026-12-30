//! Separate synthetic animation workload. No retained UI or CSS recalculation.
use canto_canvas::{
    paint::{Color, Rect},
    shader::{Track, TrackLayer},
    window::Gpu,
};
use std::time::Instant;
fn main() -> Result<(), Box<dyn std::error::Error>> {
    let (gpu, adapter) = Gpu::new(&wgpu::Instance::default(), None);
    let target = gpu.device.create_texture(&wgpu::TextureDescriptor {
        label: Some("Motion benchmark"),
        size: wgpu::Extent3d {
            width: 1280,
            height: 800,
            depth_or_array_layers: 1,
        },
        dimension: wgpu::TextureDimension::D2,
        format: wgpu::TextureFormat::Rgba8Unorm,
        mip_level_count: 1,
        sample_count: 1,
        usage: wgpu::TextureUsages::RENDER_ATTACHMENT,
        view_formats: &[],
        texture_binding_view_dimension: None,
    });
    let data: Vec<_> = (0..10_000)
        .map(|n| {
            let x = 15. + (n % 125) as f32 * 10.;
            let y = 40. + (n / 125) as f32 * 9.;
            Track {
                from: Rect::new(x, y, 7., 4.),
                to: Rect::new(x, y + 4., 7., 4.),
                radius: 2.,
                fill: Color::hex(canto_canvas::shadcn::DARK.success),
                delay: -(n % 31) as f32 * 0.08,
                duration: 0.8 + (n % 13) as f32 * 0.05,
            }
        })
        .collect();
    let layer = TrackLayer::new(&gpu, target.format(), &data)?;
    let mut samples = vec![];
    for frame in 0..140 {
        let start = Instant::now();
        layer.render(&gpu, &target, frame as f32 / 60., 1.)?;
        gpu.device.poll(wgpu::PollType::wait_indefinitely())?;
        if frame >= 20 {
            samples.push(start.elapsed())
        }
    }
    samples.sort();
    println!(
        "{} / 10,000 GPU tracks / 1280x800 / synchronized p50 {:.3} ms p95 {:.3} ms",
        adapter.get_info().name,
        samples[59].as_secs_f64() * 1000.,
        samples[113].as_secs_f64() * 1000.
    );
    Ok(())
}
