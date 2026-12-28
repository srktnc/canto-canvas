//! CPU cost of selecting across a fixed line in a retained UI.
use canto_canvas::ui::{Pointer, Ui};
use std::time::Instant;
fn main() {
    let verify = std::env::args().any(|s| s == "--verify");
    println!("case,p50_us,p95_us,checksum");
    for (case, text, extra) in [
        ("latin", "Render settings and environment lighting • é", ""),
        ("bidi", "אבג 123 שלום עולם", ""),
        ("emoji", "🇹🇷 İstanbul 🌍 café 🧑‍💻 test", ""),
        (
            "ellipsis",
            "Kamera ayarları ve çok uzun bir başlık",
            "width:140px;text-overflow:ellipsis",
        ),
        (
            "uppercase",
            "Straße İstanbul \tMerhaba",
            "text-transform:uppercase;tab-size:4",
        ),
    ] {
        let xml = format!("<Row><Text>{text}</Text></Row>");
        let css = format!("Text{{font-size:15px;height:30px;white-space:nowrap;{extra}}}");
        let mut ui = Ui::parse(&xml, &css).unwrap();
        ui.try_layout(600., 40.).unwrap();
        let mut times = Vec::with_capacity(1000);
        let mut checksum = 0u64;
        for i in 0..1100 {
            let x = (i * 13 % 480) as f32;
            let start = Instant::now();
            ui.pointer(1., 10., Pointer::Down);
            ui.pointer(x, 10., Pointer::Move);
            ui.pointer(x, 10., Pointer::Up);
            let elapsed = start.elapsed();
            if i >= 100 {
                times.push(elapsed.as_secs_f64() * 1e6);
            }
            let selected = ui.selected_text().unwrap();
            assert!(text.contains(selected));
            if verify {
                println!("{case},{i},{selected:?}");
            }
            checksum = checksum
                .wrapping_mul(31)
                .wrapping_add(selected.len() as u64);
        }
        assert_ne!(checksum, 0);
        times.sort_by(f64::total_cmp);
        if !verify {
            println!("{case},{:.4},{:.4},{checksum}", times[499], times[949]);
        }
    }
}
