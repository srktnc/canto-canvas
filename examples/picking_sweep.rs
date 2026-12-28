//! Point queries and button clicks. Check each answer before reporting.
use canto_canvas::ui::{Action, Pointer, Ui};
use std::fmt::Write;
use std::time::Instant;
fn main() {
    let paint = std::env::args().any(|s| s == "--paint");
    println!("count,case,first_us,p50_us,p95_us");
    for (cols, rows) in [(8, 4), (40, 25), (100, 100), (400, 250)] {
        let count = cols * rows;
        let mut xml = String::from("<Grid>");
        for i in 0..count {
            write!(xml, "<Button id='b{i}'/>").unwrap();
        }
        xml.push_str("</Grid>");
        let mut css = format!(
            "Grid{{display:grid;grid-template-columns:repeat({cols},3px);grid-auto-rows:3px}}Button{{background:#6055dc}}"
        );
        if paint {
            css.push_str(
                "Button{transition:background 200ms linear} Button:hover{background:#ee6767}",
            );
        }
        let mut ui = Ui::parse(&xml, &css).unwrap();
        ui.try_layout(1280., 800.).unwrap();
        if paint {
            ui.advance_animations(std::time::Duration::ZERO);
            assert_eq!(ui.scene_stats().sampled, count);
        }
        let start = Instant::now();
        let hit = ui.inspect_at(1., 1.);
        let first = start.elapsed().as_secs_f64() * 1e6;
        assert_eq!(hit, Some(1));
        for case in ["inspect", "click", "miss"] {
            let mut times = Vec::with_capacity(128);
            for k in 0..144 {
                let i = (k * 7919 + 13) % count;
                let (x, y) = ((i % cols * 3 + 1) as f32, (i / cols * 3 + 1) as f32);
                let start = Instant::now();
                let (selected, action) = match case {
                    "inspect" => (ui.inspect_at(x, y), None),
                    "click" => {
                        ui.pointer(x, y, Pointer::Down);
                        (None, ui.pointer(x, y, Pointer::Up))
                    }
                    _ => (ui.inspect_at(1279., 799.), None),
                };
                let elapsed = start.elapsed().as_secs_f64() * 1e6;
                if k >= 16 {
                    times.push(elapsed);
                }
                match case {
                    "inspect" => assert_eq!(selected, Some(i + 1)),
                    "click" => assert_eq!(action, Some(Action::Click(format!("b{i}")))),
                    _ => assert_eq!(selected, Some(0)),
                }
            }
            times.sort_by(f64::total_cmp);
            println!(
                "{count},{case},{first:.4},{:.4},{:.4}",
                times[63], times[121]
            );
        }
    }
}
