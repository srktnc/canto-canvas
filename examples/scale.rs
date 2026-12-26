//! Stress workloads, independent of the matched 100/1,000 tile comparison.
use canto_canvas::{paint::Canvas, ui::Ui, virtual_list::VirtualList, window::Gpu};
use std::{
    hint::black_box,
    time::{Duration, Instant},
};
fn samples(label: &str, mut frame: impl FnMut(usize)) {
    let mut times = Vec::with_capacity(120);
    for i in 0..140 {
        let start = Instant::now();
        frame(i);
        if i >= 20 {
            times.push(start.elapsed());
        }
    }
    times.sort_unstable();
    println!(
        "{label},{:.6},{:.6}",
        times[59].as_secs_f64() * 1000.,
        times[113].as_secs_f64() * 1000.
    );
}
fn main() {
    println!("workload,p50_ms,p95_ms");
    let mut list = VirtualList::new(1_000_000, 28.);
    list.set_viewport(800.);
    samples("million_row_range_lookup", |i| {
        list.jump_to(list.max_offset() * (i * 61 % 139) as f64 / 138.);
        let range = list.visible(2);
        assert!(range.len() <= 34 && !range.is_empty());
        black_box(range);
    });
    let (gpu, _) = Gpu::new(&wgpu::Instance::default(), None);
    let target = gpu.device.create_texture(&wgpu::TextureDescriptor {
        label: Some("scale"),
        size: wgpu::Extent3d {
            width: 1280,
            height: 800,
            depth_or_array_layers: 1,
        },
        mip_level_count: 1,
        sample_count: 1,
        dimension: wgpu::TextureDimension::D2,
        format: wgpu::TextureFormat::Rgba8Unorm,
        usage: wgpu::TextureUsages::RENDER_ATTACHMENT,
        view_formats: &[],
        texture_binding_view_dimension: None,
    });
    let mut canvas = Canvas::new(&gpu);
    for (count, cols, w, h, animated) in [
        (1000, 40, 30, 30, false),
        (10000, 125, 10, 10, true),
        (100000, 400, 3, 3, false),
    ] {
        let mut css = format!(
            "Grid{{display:grid; grid-template-columns:repeat({cols},{w}px);grid-auto-rows:{h}px}}Box{{background:#ae99ff}}"
        );
        if animated {
            css.push_str("Box{animation: fade 1s linear infinite alternate}@keyframes fade{from{background:#ae99ff}to{background:#206fc0}}")
        }
        let mut ui = Ui::parse(&format!("<Grid>{}</Grid>", "<Box/>".repeat(count)), &css).unwrap();
        ui.try_layout(1280., 800.).unwrap();
        assert!(ui.elements()[1..].iter().all(|e| e.bounds.w > 0.
            && e.bounds.h > 0.
            && e.bounds.x + e.bounds.w <= 1280.
            && e.bounds.y + e.bounds.h <= 800.));
        samples(
            &format!(
                "{count}_{}",
                if animated {
                    "color_animations"
                } else {
                    "static"
                }
            ),
            |i| {
                canvas.frame(&gpu, &target, 1., |c, _| {
                    ui.draw_at(c, Duration::from_secs_f64(i as f64 / 60.), |_, _| {})
                });
                gpu.device
                    .poll(wgpu::PollType::wait_indefinitely())
                    .unwrap();
            },
        );
        assert_eq!(ui.animating(), animated);
        assert_eq!(canvas.batch_stats().instances, count);
    }
}
