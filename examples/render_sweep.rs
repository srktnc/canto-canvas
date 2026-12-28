//! Fixed offscreen workloads. CPU time includes encoding and queue submission.
//! Total time additionally includes the GPU completion fence.
use canto_canvas::{
    paint::{Canvas, Color, DisplayList, Rect},
    ui::Ui,
    window::Gpu,
};
use std::time::{Duration, Instant};

fn main() {
    let (gpu, adapter) = Gpu::new(&wgpu::Instance::default(), None);
    eprintln!("{:?}", adapter.get_info().name);
    let mut c = Canvas::new(&gpu);
    let target = canto_canvas::shader::viewport(&gpu, &mut c, "test", 1280, 800).unwrap();
    let mut list = DisplayList::default();
    for i in 0..1000 {
        list.fill(
            Rect::new((i % 40) as f32 * 30., (i / 40) as f32 * 30., 26., 23.),
            4.,
            Color::rgb(140, 110, 255),
        );
    }
    let mut labels = DisplayList::default();
    for i in 0..180 {
        labels.label(
            Rect::new((i % 6) as f32 * 210., (i / 6) as f32 * 26., 205., 24.),
            "Inspector • Transform",
            14.,
            Color::white(),
            canto_canvas::paint::Align::Left,
        )
    }
    let phases = std::env::args().any(|s| s == "--phases");
    let traffic = std::env::args().any(|s| s == "--traffic");
    println!(
        "case,cpu_p50_us,total_p50_us,total_p95_us,box_draws,uploaded,reused,instance_bytes{}",
        if phases {
            ",cpu_p95_us,wait_p50_us,wait_p95_us,upload_bytes"
        } else if traffic {
            ",upload_bytes"
        } else {
            ""
        }
    );
    for case in if traffic {
        ["rounded", "sparse", "moving", "opposite", "paint", "mixed"]
    } else {
        ["square", "rounded", "sparse", "moving", "display", "labels"]
    } {
        let motion = "animation:slide 2s linear infinite alternate";
        let extra = match case {
            "opposite" => "Box:nth-child(even){animation-direction:alternate-reverse}",
            "paint" => "Box{animation:tint 1s linear infinite alternate}",
            "mixed" => {
                "Box{animation:slide 2s linear infinite alternate,tint 1s linear infinite alternate}"
            }
            _ => "",
        };
        let css = format!(
            "Grid{{display:grid;grid-template-columns:repeat(40,26px);grid-auto-rows:23px;gap:4px}} Box{{background:#ae99ff;border-radius:{}px;{}}} .end{{{}}} @keyframes slide{{from{{transform:translateY(0px)}}to{{transform:translateY(12px)}}}}",
            if case == "square" { 0 } else { 5 },
            if matches!(case, "moving" | "opposite") {
                motion
            } else {
                ""
            },
            if case == "sparse" { motion } else { "" }
        );
        let mut ui = Ui::parse(
            &format!(
                "<Grid><Box class='end'/>{}<Box class='end'/></Grid>",
                "<Box/>".repeat(998)
            ),
            &format!(
                "{css} @keyframes tint{{from{{background:red}}to{{background:blue}}}} {extra}"
            ),
        )
        .unwrap();
        ui.layout(1280., 800.);
        let mut cpu = Vec::with_capacity(120);
        let mut wait = Vec::with_capacity(120);
        let mut total = Vec::with_capacity(120);
        for i in 0..140 {
            let start = Instant::now();
            c.frame(&gpu, &target, 1., |c, _| match case {
                "display" => list.replay(c).unwrap(),
                "labels" => labels.replay(c).unwrap(),
                _ => ui.draw_at(c, Duration::from_secs_f64(i as f64 / 60.), |_, _| {}),
            });
            let encoded = start.elapsed();
            gpu.device
                .poll(wgpu::PollType::wait_indefinitely())
                .unwrap();
            if i >= 20 {
                let elapsed = start.elapsed();
                cpu.push(encoded.as_nanos());
                total.push(elapsed.as_nanos());
                wait.push((elapsed - encoded).as_nanos());
            }
        }
        cpu.sort_unstable();
        total.sort_unstable();
        wait.sort_unstable();
        let stats = c.batch_stats();
        println!(
            "{case},{:.1},{:.1},{:.1},{},{},{},{}{}",
            cpu[59] as f64 / 1000.,
            total[59] as f64 / 1000.,
            total[113] as f64 / 1000.,
            stats.draws,
            stats.uploaded_instances,
            stats.reused,
            c.instance_buffer_bytes(),
            if phases {
                format!(
                    ",{:.1},{:.1},{:.1},{}",
                    cpu[113] as f64 / 1000.,
                    wait[59] as f64 / 1000.,
                    wait[113] as f64 / 1000.,
                    c.instance_upload_bytes()
                )
            } else if traffic {
                format!(",{}", c.instance_upload_bytes())
            } else {
                String::new()
            }
        );
    }
}
