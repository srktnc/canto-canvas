//! Separate the CPU animation clock from drawing and GPU submission.
use canto_canvas::ui::Ui;
use std::time::{Duration, Instant};
fn main() {
    println!("case,count,p50_us,p95_us");
    for count in [100, 1000] {
        for case in ["tiles", "depth", "sparse_depth"] {
            let xml = format!(
                "<Window><Grid>{}</Grid></Window>",
                r#"<Box/><Box class="reverse"/>"#.repeat(count / 2)
            );
            let mut css = String::from(
                "Window{padding:50px 40px} Grid{display:grid;grid-template-columns:repeat(40,26px);grid-auto-rows:23px;gap:4px} Box{background:#ae99ff;border-radius:5px}",
            );
            if case == "tiles" {
                css.push_str("Box{animation:slide 1s linear infinite alternate}@keyframes slide{from{transform:translateY(0px)}to{transform:translateY(12px)}}");
            } else {
                css.push_str("Grid{transform-style:preserve-3d;perspective:1000px}@keyframes slide{from{transform:translateZ(-20px)}to{transform:translateZ(20px)}}");
                css.push_str(if case == "depth" {
                    "Box"
                } else {
                    "Box:nth-child(odd)"
                });
                css.push_str("{animation:slide 1s linear infinite alternate}");
            }
            if case != "sparse_depth" {
                css.push_str("Box.reverse{animation-direction:alternate-reverse}");
            }
            let mut ui = Ui::parse(&xml, &css).unwrap();
            ui.try_layout(1280., 800.).unwrap();
            let mut times = Vec::with_capacity(120);
            for i in 0..140 {
                let start = Instant::now();
                ui.advance_animations(Duration::from_secs_f64(i as f64 / 60.));
                let us = start.elapsed().as_secs_f64() * 1e6;
                if i >= 20 {
                    times.push(us);
                }
                assert_eq!(
                    ui.scene_stats().sampled,
                    if case == "sparse_depth" {
                        count / 2
                    } else {
                        count
                    }
                );
            }
            times.sort_by(f64::total_cmp);
            println!("{case},{count},{:.3},{:.3}", times[59], times[113]);
        }
    }
}
