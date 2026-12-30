use canto_shadcn::*;
use std::{hint::black_box, time::Instant};
fn sample(name: &str, mut run: impl FnMut()) {
    let mut times = Vec::with_capacity(300);
    for i in 0..320 {
        let t = Instant::now();
        run();
        if i >= 20 {
            times.push(t.elapsed().as_nanos());
        }
    }
    times.sort_unstable();
    println!("{name},{},{}", times[149], times[284]);
}
fn main() {
    println!("case,p50_ns,p95_ns");
    let mut c = Choice::default();
    sample("select", || {
        black_box(c.step(100, false, |i| i % 3 != 0));
    });
    sample("tokens", || {
        for i in 0..256 {
            black_box(if black_box(i) % 2 == 0 { DARK } else { LIGHT });
        }
    });
    sample("app_css", || {
        black_box(DARK.application("Window{gap:16px}"));
    });
    sample("button", || {
        black_box(Control::Switch(true).view("enabled", "Enabled"));
    });
    sample("dialog", || {
        black_box(Overlay::Dialog.view("info", "Details", "Confirm changes"));
    });
    sample("options", || {
        black_box(options(
            "q",
            &["Save", "Save As", "Close", "Export"],
            "save",
            Some(1),
        ));
    });
    sample("calendar", || {
        black_box(calendar("c", 2028, 2, Some(29)).unwrap());
    });
    sample("tabs", || {
        black_box(tabs("tab", &["Build", "Preview", "Release"], 1));
    });
    sample("feedback", || {
        black_box((progress(43), skeleton(6), toast("Saved", false)));
    });
}
