//! Compare style changes on distant leaves with adjacent and single edits.
use canto_canvas::ui::Ui;
use std::time::Instant;
fn main() {
    let xml = format!(
        "<Root><Box id='a'/><Box id='b'/>{}<Box id='c'/></Root>",
        "<Box/>".repeat(997)
    );
    println!("case,styles,layout_passes,p50_us,p95_us");
    for (name, ids) in [
        ("single", &["a"][..]),
        ("adjacent", &["a", "b"]),
        ("distant", &["a", "c"]),
    ] {
        for property in [false, true] {
            let mut ui = Ui::parse(&xml, "Box{height:1px}.hot{background:red}").unwrap();
            ui.try_layout(400., 1000.).unwrap();
            let mut samples = Vec::with_capacity(120);
            for n in 0..140 {
                let start = Instant::now();
                for id in ids {
                    if property {
                        ui.set_property(id, "background", if n % 2 == 0 { "red" } else { "blue" })
                            .unwrap()
                    } else {
                        assert!(ui.set_class(id, if n % 2 == 0 { "hot" } else { "" }))
                    }
                }
                ui.try_layout(400., 1000.).unwrap();
                if n >= 20 {
                    samples.push(start.elapsed())
                }
            }
            samples.sort_unstable();
            let stats = ui.layout_stats();
            println!(
                "{name}_{},{},{},{:.2},{:.2}",
                if property { "inline" } else { "class" },
                stats.styles_resolved,
                stats.layout_passes,
                samples[59].as_secs_f64() * 1e6,
                samples[113].as_secs_f64() * 1e6
            );
        }
    }
}
