//! Retained label workloads. Optional prefix writes untimed RGBA reference frames.
use canto_canvas::{paint::Canvas, shader::Viewport3D, ui::Ui, window::Gpu};
use std::time::{Duration, Instant};

fn main() {
    let (g, adapter) = Gpu::new(&wgpu::Instance::default(), None);
    eprintln!("{:?}", adapter.get_info());
    let mut c = Canvas::new(&g);
    let target = Viewport3D::new(&g, &mut c, "labels", [1280, 800]).unwrap();
    let capture = std::env::args().nth(1);
    println!("case,labels,cpu_p50_us,total_p50_us,total_p95_us");
    for (case, label, extra) in [
        ("ascii", "Render layer", ""),
        (
            "ellipsis",
            "Inspector / Local Transform / Rotation",
            "white-space:nowrap;text-overflow:ellipsis",
        ),
        ("mixed", "🌍 Dünya שלום", ""),
        (
            "wrapped",
            "Kamera konumu ve sahne seçenekleri",
            "line-clamp:2",
        ),
        ("editing", "Layer", ""),
    ] {
        let mut xml = String::from("<Grid>");
        for i in 0..160 {
            xml.push_str(&format!("<Text id='t{i}'>{label} {i}</Text>"));
        }
        xml.push_str("</Grid>");
        let css = format!(
            "Grid{{display:grid;grid-template-columns:repeat(8,160px);grid-auto-rows:40px}}
            Text{{font-size:13px;line-height:17px;color:white;padding:2px;{extra}}}"
        );
        let mut ui = Ui::parse(&xml, &css).unwrap();
        ui.try_layout(1280., 800.).unwrap();
        assert_eq!(ui.elements().len(), 161);
        let mut cpu = Vec::with_capacity(120);
        let mut total = Vec::with_capacity(120);
        for i in 0..140 {
            let start = Instant::now();
            if case == "editing" {
                assert!(ui.set_text("t3", &format!("Layer {i}")));
                ui.try_layout(1280., 800.).unwrap();
            }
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
            if matches!(i, 0 | 19)
                && let Some(prefix) = &capture
            {
                std::fs::write(
                    format!("{prefix}-{case}-{i}.rgba"),
                    target.read_rgba(&g).unwrap(),
                )
                .unwrap();
            }
        }
        cpu.sort_by(f64::total_cmp);
        total.sort_by(f64::total_cmp);
        println!(
            "{case},160,{:.3},{:.3},{:.3}",
            cpu[59], total[59], total[113]
        );
    }
}
