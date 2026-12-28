//! CPU text search and fenced line graph. Run in release mode.
use canto_canvas::{
    editor::Document,
    paint::{Canvas, Color},
    shader::viewport,
    widgets::graph::Plot,
    window::Gpu,
};
use std::{hint::black_box, time::Instant};
fn measure(name: &str, mut run: impl FnMut()) {
    let mut values = Vec::with_capacity(60);
    for i in 0..70 {
        let start = Instant::now();
        run();
        if i >= 10 {
            values.push(start.elapsed());
        }
    }
    values.sort_unstable();
    println!(
        "{name},{:.2},{:.2}",
        values[29].as_secs_f64() * 1e6,
        values[56].as_secs_f64() * 1e6
    );
}
fn main() {
    for (name, line, q) in [("ascii", "A B ", "A"), ("unicode", "π e\u{301} ", "π")] {
        let d = Document::new(&line.repeat(500), true);
        measure(name, || assert_eq!(d.matches(black_box(q)).count(), 500));
    }
    let (g, _) = Gpu::new(&wgpu::Instance::default(), None);
    let mut canvas = Canvas::new(&g);
    let target = viewport(&g, &mut canvas, "chart", 640, 320).unwrap();
    let data: Vec<_> = (0..20000)
        .map(|i| {
            if i % 431 == 0 {
                1.5
            } else {
                (i as f32 * 0.004).sin()
            }
        })
        .collect();
    measure("chart", || {
        canvas.frame(&g, &target, 1., |c, b| {
            Plot::Line(&data).draw(c, b, Color::white())
        });
        g.device.poll(wgpu::PollType::wait_indefinitely()).unwrap();
    });
}
