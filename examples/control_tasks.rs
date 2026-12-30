use canto_canvas::widgets::*;
use std::{hint::black_box, time::Instant};
fn sample(name: &str, mut f: impl FnMut()) {
    let mut times = Vec::with_capacity(200);
    for i in 0..220 {
        let t = Instant::now();
        f();
        if i >= 20 {
            times.push(t.elapsed().as_nanos());
        }
    }
    times.sort_unstable();
    println!("{name},{},{}", times[99], times[189]);
}
fn main() {
    println!("task,p50_ns,p95_ns");
    sample("focus", || {
        assert_eq!(
            behavior::next_enabled(1000, None, false, |i| i == black_box(900)),
            Some(900)
        )
    });
}
