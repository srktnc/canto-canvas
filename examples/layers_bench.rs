//! Benchmarks the graph scheduler and a single animated tile in a retained UI.
use canto_canvas::{
    paint::{
        Color, DisplayList, Rect,
        graph::{Layer, Pass, RenderGraph},
    },
    window::Gpu,
};
use std::time::{Duration, Instant};
fn main() {
    let (gpu, adapter) = Gpu::new(&wgpu::Instance::default(), None);
    println!(
        "{}; time in microseconds, 20 warmup, 120 samples",
        adapter.get_info().name
    );
    let mut g = RenderGraph::new(&gpu, 8 * 1024 * 1024);
    for _ in 0..256 {
        g.add([4, 4], Pass::List(DisplayList::default())).unwrap();
    }
    let mut list = DisplayList::default();
    list.fill(Rect::new(0., 0., 124., 124.), 4., Color::white());
    let source = g.add([124, 124], Pass::List(list)).unwrap();
    let layers: Vec<_> = (0..128)
        .map(|i| Layer {
            source,
            bounds: Rect::new((i % 8 * 128) as f32, (i / 8 * 128) as f32, 124., 124.),
            opacity: 1.,
        })
        .collect();
    let mut tile = layers[0];
    let output = g.add([1024, 1024], Pass::Composite(layers)).unwrap();
    let wait = || {
        gpu.device
            .poll(wgpu::PollType::wait_indefinitely())
            .unwrap();
    };
    g.render(output, 1., Duration::ZERO).unwrap();
    wait();
    for motion in [false, true] {
        let mut samples = Vec::with_capacity(120);
        let repetitions = if motion { 1 } else { 100 };
        for frame in 0..140 {
            let start = Instant::now();
            if motion {
                tile.opacity = if frame % 2 == 0 { 0.25 } else { 0.75 };
                g.set_layer(output, 0, tile).unwrap();
            }
            for _ in 0..repetitions {
                let stats = std::hint::black_box(g.render(output, 1., Duration::ZERO).unwrap());
                assert_eq!(stats.drawn, usize::from(motion));
            }
            if motion {
                wait();
            }
            if frame >= 20 {
                samples.push(start.elapsed().as_secs_f64() * 1e6 / f64::from(repetitions));
            }
        }
        samples.sort_by(f64::total_cmp);
        println!(
            "{} p50 {:.3} p95 {:.3}",
            if motion {
                "tile + GPU wait"
            } else {
                "cached CPU"
            },
            samples[59],
            samples[113]
        );
    }
}
