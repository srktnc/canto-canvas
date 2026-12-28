//! Retained scrolling without recycling rows. Optional prefix captures RGBA output.
use canto_canvas::{paint::Canvas, shader::Viewport3D, ui::Ui, window::Gpu};
use std::time::{Duration, Instant};
fn main() {
    let (g, a) = Gpu::new(&wgpu::Instance::default(), None);
    eprintln!("{:?}", a.get_info());
    let mut c = Canvas::new(&g);
    let surface = Viewport3D::new(&g, &mut c, "scroll", [640, 480]).unwrap();
    let capture = std::env::args().nth(1);
    println!("case,rows,scroll_p50_us,cpu_p50_us,total_p50_us,total_p95_us");
    for (kind, n) in [
        ("boxes", 100),
        ("boxes", 1000),
        ("boxes", 10000),
        ("labels", 1000),
    ] {
        let mut xml = String::from("<Window><List>");
        for i in 0..n {
            if kind == "boxes" {
                xml.push_str("<Row/>")
            } else {
                xml.push_str(&format!("<Row>Item {i} • Settings</Row>"));
            }
        }
        xml.push_str("</List></Window>");
        let mut ui=Ui::parse(&xml,"List{height:360px;width:600px;overflow:auto} Row{height:24px;flex-shrink:0;overflow:hidden;font-size:14px;color:white;background:#252530}Row:nth-child(even){background:#404050}").unwrap();
        ui.try_layout(640., 480.).unwrap();
        assert_eq!(
            ui.elements().last().unwrap().bounds.y,
            ((n - 1) * 24) as f32
        );
        let mut scroll = Vec::with_capacity(60);
        let mut cpu = Vec::with_capacity(60);
        let mut total = Vec::with_capacity(60);
        for i in 0..70 {
            let start = Instant::now();
            assert!(ui.scroll(25., 10., 0., 13.));
            let input = start.elapsed();
            c.frame(&g, surface.texture(), 1., |c, _| {
                ui.draw_at(c, Duration::from_millis(i * 16), |_, _| {})
            });
            let encoded = start.elapsed();
            g.device.poll(wgpu::PollType::wait_indefinitely()).unwrap();
            let elapsed = start.elapsed();
            if i >= 10 {
                scroll.push(input.as_secs_f64() * 1e6);
                cpu.push(encoded.as_secs_f64() * 1e6);
                total.push(elapsed.as_secs_f64() * 1e6);
            }
            assert_eq!(
                ui.inspect_at(25., 10.),
                Some(2 + ((i as usize + 1) * 13 + 10) / 24)
            );
            if matches!(i, 0 | 9 | 69)
                && let Some(prefix) = &capture
            {
                std::fs::write(
                    format!("{prefix}-{kind}-{n}-{i}.rgba"),
                    surface.read_rgba(&g).unwrap(),
                )
                .unwrap();
            }
        }
        scroll.sort_by(f64::total_cmp);
        cpu.sort_by(f64::total_cmp);
        total.sort_by(f64::total_cmp);
        println!(
            "{kind},{n},{:.3},{:.3},{:.3},{:.3}",
            scroll[29], cpu[29], total[29], total[56]
        );
    }
}
