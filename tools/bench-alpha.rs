//! Isolated RGBA premultiplication benchmark. Build with rustc --edition 2024 -O.
#[path = "../crates/graphics/canto-paint/src/assets/alpha.rs"]
mod alpha;
use std::{hint::black_box, time::Instant};

fn main() {
    for (w, h) in [(512, 512), (1920, 1080), (3840, 2160)] {
        let source: Vec<_> = (0..w * h)
            .map(|i: u32| i.wrapping_mul(0x9e3779b9).to_le_bytes())
            .collect();
        let mut pixels = source.clone();
        let mut other = source.clone();
        alpha::scalar(&mut other);
        alpha::apply(&mut pixels);
        assert_eq!(pixels, other);
        drop(other);
        let mut samples = [vec![], vec![], vec![]];
        for i in 0..70 {
            for j in [i % 3, (i + 1) % 3, (i + 2) % 3] {
                pixels.copy_from_slice(&source);
                let start = Instant::now();
                match j {
                    0 => alpha::scalar(black_box(&mut pixels)),
                    1 => alpha::convert(black_box(&mut pixels)),
                    _ => alpha::apply(black_box(&mut pixels)),
                }
                black_box(&pixels);
                if i >= 10 {
                    samples[j].push(start.elapsed())
                }
            }
        }
        for (mut times, method) in samples
            .into_iter()
            .zip(["baseline", "single-thread", "current"])
        {
            times.sort_unstable();
            println!(
                "{w}x{h} {method} p50 {:.4} ms p95 {:.4} ms",
                times[29].as_secs_f64() * 1e3,
                times[56].as_secs_f64() * 1e3
            );
        }
    }
}
