use canto_canvas::paint::{Color, DisplayList, Rect};
use std::{hint::black_box, time::Instant};
fn main() {
    println!("instances,p50_ns,p95_ns");
    for n in [256, 10000, 100000] {
        let data: Vec<_> = (0..n).collect();
        let mut times = vec![];
        for i in 0..45 {
            let t = Instant::now();
            let list = DisplayList::record(&data, |&x, l| {
                l.fill(Rect::new(x as f32, 0., 4., 4.), 1., Color::white())
            });
            black_box(&list);
            if i >= 5 {
                times.push(t.elapsed().as_nanos());
            }
        }
        times.sort_unstable();
        println!("{n},{},{}", times[19], times[37]);
    }
}
