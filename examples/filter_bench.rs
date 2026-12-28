//! Fenced CSS filter timing. Compare the same input before and after fusion.
use canto_canvas::{paint::Canvas, shader::viewport, ui::Ui, window::Gpu};
use std::time::Instant;
fn main() {
    let (gpu, adapter) = Gpu::new(&wgpu::Instance::default(), None);
    eprintln!(
        "{} 640x400, 20 warmups, 120 samples",
        adapter.get_info().name
    );
    let mut c = Canvas::new(&gpu);
    let target = viewport(&gpu, &mut c, "output", 640, 400).unwrap();
    println!("filter,p50_us,p95_us");
    for (name, filter) in [
        ("one", "blur(5px)"),
        ("two", "blur(3px) blur(4px)"),
        ("separated", "blur(3px) contrast(120%) blur(4px)"),
    ] {
        let mut ui=Ui::parse("<Root><Panel/></Root>",&format!("Panel{{width:560px;height:320px;margin:40px;background:repeating-linear-gradient(45deg,red 0 16px,blue 16px 32px);filter:{filter}}}")).unwrap();
        ui.try_layout(640., 400.).unwrap();
        let mut times = Vec::with_capacity(120);
        for i in 0..140 {
            let start = Instant::now();
            c.frame(&gpu, &target, 1., |c, _| ui.draw(c, |_, _| {}));
            gpu.device
                .poll(wgpu::PollType::wait_indefinitely())
                .unwrap();
            if i >= 20 {
                times.push(start.elapsed())
            }
        }
        times.sort_unstable();
        println!(
            "{name},{:.2},{:.2}",
            times[59].as_secs_f64() * 1e6,
            times[113].as_secs_f64() * 1e6
        );
    }
}
