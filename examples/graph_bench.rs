//! Fenced 5,000-node canvas benchmark, panning over a 100-column grid.
use canto_canvas::{
    paint::Canvas,
    shader::viewport,
    ui::Pointer,
    widgets::graph::{Graph, Node},
    window::Gpu,
};
use std::time::Instant;
fn main() {
    let (gpu, _) = Gpu::new(&wgpu::Instance::default(), None);
    let mut c = Canvas::new(&gpu);
    let target = viewport(&gpu, &mut c, "graph", 960, 640).unwrap();
    let mut g = Graph::default();
    for i in 0..5000 {
        g.nodes.insert(
            i,
            Node {
                at: [(i % 100) as f32 * 210., (i / 100) as f32 * 108.],
                title: format!("Stage {i}"),
            },
        );
        if i % 100 != 0 {
            assert!(g.connect(i - 1, i))
        }
    }
    let linear = std::env::args().any(|s| s == "--linear");
    g.pointer([180., 90.], Pointer::Down);
    let index = (!linear).then(|| g.index());
    let mut times = Vec::with_capacity(60);
    for i in 0..70 {
        let shift = -(i as f32) * 40.;
        let start = Instant::now();
        c.frame(&gpu, &target, 1., |c, area| {
            if let Some(index) = &index {
                index.draw(c, area, [shift, 0.])
            } else {
                g.draw_offset(c, area, [shift, 0.])
            }
        });
        gpu.device
            .poll(wgpu::PollType::wait_indefinitely())
            .unwrap();
        if i >= 10 {
            times.push(start.elapsed())
        }
    }
    times.sort_unstable();
    println!(
        "graph,{:.2},{:.2}",
        times[29].as_secs_f64() * 1e6,
        times[56].as_secs_f64() * 1e6
    );
}
