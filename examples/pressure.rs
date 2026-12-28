//! Native full-visibility stress tests, including CPU and GPU resource counts.
use canto_canvas::{
    paint::Canvas,
    shader::viewport,
    ui::{Damage, SurfaceCache, Ui},
    window::Gpu,
};
use std::time::{Duration, Instant};
fn measure(name: &str, mut run: impl FnMut(usize)) {
    let mut times = Vec::with_capacity(120);
    for i in 0..140 {
        let start = Instant::now();
        run(i);
        let elapsed = start.elapsed();
        if i >= 20 {
            times.push(elapsed)
        }
    }
    times.sort_unstable();
    println!(
        "{name},{:.6},{:.6}",
        times[59].as_secs_f64() * 1000.,
        times[113].as_secs_f64() * 1000.
    );
}
fn main() {
    let (g, adapter) = Gpu::new(&wgpu::Instance::default(), None);
    eprintln!(
        "{} {:?} 1280x800",
        adapter.get_info().name,
        adapter.get_info().backend
    );
    let mut c = Canvas::new(&g);
    let target = viewport(&g, &mut c, "out", 1280, 800).unwrap();
    let wait = || {
        g.device.poll(wgpu::PollType::wait_indefinitely()).unwrap();
    };
    let time = |i: usize| Duration::from_secs_f64(i as f64 / 60.);
    println!("case,p50_ms,p95_ms");
    {
        let xml = format!(
            "<Window>{}</Window>",
            format!("<Grid>{}</Grid>", "<Box/>".repeat(12500)).repeat(8)
        );
        let mut ui=Ui::parse(&xml,"Grid{height:75px;display:grid;grid-template-columns:repeat(500,2px);grid-auto-rows:3px}Box{background:#ae99ff}").unwrap();
        ui.try_layout(1280., 800.).unwrap();
        let boxes = ui.elements().iter().filter(|e| e.tag == "Box");
        assert_eq!(boxes.clone().count(), 100000);
        for (i, e) in boxes.enumerate() {
            let r = e.bounds;
            assert_eq!(
                (r.x, r.y, r.w, r.h),
                ((i % 500 * 2) as f32, (i / 500 * 3) as f32, 2., 3.)
            );
        }
        measure("100k_8_runs", |i| {
            c.frame(&g, &target, 1., |c, _| ui.draw_at(c, time(i), |_, _| {}));
            wait();
            let stats = c.batch_stats();
            assert_eq!((stats.instances, stats.draws), (100000, 8));
            if i > 0 {
                assert_eq!((stats.uploaded_instances, stats.reused), (0, 100000))
            }
        });
        eprintln!(
            "host_instance_bytes={} gpu_instance_bytes={}",
            c.host_instance_bytes(),
            c.instance_buffer_bytes()
        );
        let mut cache = SurfaceCache::default();
        let cached = |cache: &mut SurfaceCache, c: &mut Canvas, ui: &mut Ui, i| {
            cache.render(&g, c, ui, [1280, 800], 1., time(i)).unwrap()
        };
        assert_eq!(cached(&mut cache, &mut c, &mut ui, 140), Damage::Full);
        wait();
        measure("100k_clean_cpu_only", |i| {
            assert_eq!(cached(&mut cache, &mut c, &mut ui, 141 + i), Damage::Clean)
        });
    }
    for n in [10000, 100000] {
        let xml = format!("<Grid>{}</Grid>", "<Box/>".repeat(n));
        let mut ui=Ui::parse(&xml,"Grid{display:grid;grid-template-columns:repeat(400,3px);grid-auto-rows:3px}Box{background:#ae99ff;animation:fade 1s linear infinite alternate}@keyframes fade{from{background:#ae99ff}to{background:#206fc0}}").unwrap();
        ui.try_layout(1280., 800.).unwrap();
        assert_eq!(ui.elements()[n].bounds.y, (n / 400 * 3 - 3) as f32);
        let layer = ui.gpu_keyframes(&g, target.format()).unwrap();
        let layer_target = viewport(&g, &mut c, &format!("layer{n}"), 1280, 800).unwrap();
        measure(&format!("{n}_gpu_keyframes"), |i| {
            layer.render(&g, &layer_target, i as f32 / 60., 1.).unwrap();
            wait();
        });
        measure(&format!("{n}_ui_keyframes"), |i| {
            c.frame(&g, &target, 1., |c, _| ui.draw_at(c, time(i), |_, _| {}));
            wait();
            assert_eq!(c.batch_stats().instances, n);
        });
    }
}
