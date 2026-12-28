//! Time ordered panels, including cache hits, eviction and independent updates.
use canto_canvas::{paint::Canvas, shader::Viewport3D, ui::Ui, window::Gpu};
use std::time::{Duration, Instant};
fn main() {
    let (g, adapter) = Gpu::new(&wgpu::Instance::default(), None);
    eprintln!("{:?}", adapter.get_info());
    let mut c = Canvas::new(&g);
    let target = Viewport3D::new(&g, &mut c, "out", [1280, 800]).unwrap();
    let capture = std::env::args().nth(1);
    println!("case,panels,draws,submits,reused,bytes,cpu_p50_us,total_p50_us,total_p95_us");
    for (case, n) in [
        ("static", 1),
        ("static", 4),
        ("static", 8),
        ("translate", 8),
        ("patch", 8),
        ("static", 12),
    ] {
        let row = format!("<Row><Box class='first'/>{}</Row>", "<Box/>".repeat(99));
        let xml = format!("<Window>{}</Window>", row.repeat(n));
        let motion = match case {
            "translate" => {
                "Row{animation:move 1s linear infinite alternate}Row:nth-child(even){animation-direction:alternate-reverse}"
            }
            "patch" => ".first{animation:move 1s linear infinite alternate}",
            _ => "",
        };
        let css = format!(
            "Row{{height:60px;flex-direction:row}} Box{{width:12px;height:56px;border-radius:3px;background:#ca5544}} Row:nth-child(even) Box{{background:#33ccaa}} @keyframes move{{from{{transform:translateX(0px)}}to{{transform:translateX(60px)}}}} {motion}"
        );
        let mut ui = Ui::parse(&xml, &css).unwrap();
        ui.try_layout(1280., 800.).unwrap();
        let mut cpu = Vec::with_capacity(120);
        let mut total = Vec::with_capacity(120);
        for i in 0..140 {
            let start = Instant::now();
            c.frame(&g, target.texture(), 1., |c, _| {
                ui.draw_at(c, Duration::from_secs_f64(i as f64 / 60.), |_, _| {})
            });
            let encoded = start.elapsed();
            g.device.poll(wgpu::PollType::wait_indefinitely()).unwrap();
            let elapsed = start.elapsed();
            if i >= 20 {
                cpu.push(encoded.as_secs_f64() * 1e6);
                total.push(elapsed.as_secs_f64() * 1e6);
            }
            assert_eq!(c.batch_stats().draws, n);
            assert_eq!(c.batch_stats().instances, n * 100);
            if matches!(i, 0 | 7 | 19)
                && let Some(prefix) = &capture
            {
                let pixels = target.read_rgba(&g).unwrap();
                std::fs::write(format!("{prefix}-{case}-{n}-{i}.rgba"), pixels).unwrap();
            }
        }
        cpu.sort_by(f64::total_cmp);
        total.sort_by(f64::total_cmp);
        let stats = c.batch_stats();
        println!(
            "{case},{n},{},{},{},{},{:.3},{:.3},{:.3}",
            stats.draws,
            c.box_submissions(),
            stats.reused,
            c.instance_upload_bytes(),
            cpu[59],
            total[59],
            total[113]
        );
    }
}
