//! Isolated comparison of old and new Studio interpolation. No rendering.
use canto_canvas::choreography::{Timeline, cubic_bezier};
use std::{hint::black_box, time::Instant};
fn previous([a, b, c, d]: [f32; 4], progress: f32) -> f32 {
    let mut curve = Timeline::default();
    curve
        .key(0., 0., &format!("cubic-bezier({a},{b},{c},{d})"))
        .unwrap();
    curve.key(1., 1., "linear").unwrap();
    curve.sample(progress)
}
fn main() {
    let values = [
        [0.42, 0., 1., 1.],
        [0., 0., 0.58, 1.],
        [0.25, 0.25, 0.75, 0.75],
        [0.42, 0., 0.58, 1.],
    ];
    for v in values {
        for tick in 0..=300 {
            let t = tick as f32 / 300.;
            assert_eq!(previous(v, t), cubic_bezier(v, t).unwrap())
        }
    }
    let mut samples = [vec![], vec![]];
    for i in 0..140 {
        for pass in [i % 2, 1 - i % 2] {
            let start = Instant::now();
            for layer in 0..128 {
                let v = black_box(values[layer % 4]);
                let t = black_box(((i + layer) % 150) as f32 / 150.);
                black_box(if pass == 0 {
                    previous(v, t)
                } else {
                    cubic_bezier(v, t).unwrap()
                });
            }
            let elapsed = start.elapsed();
            if i >= 20 {
                samples[pass].push(elapsed)
            }
        }
    }
    for (label, mut times) in ["parsed", "numeric"].into_iter().zip(samples) {
        times.sort_unstable();
        println!(
            "{label},{:.3},{:.3}",
            times[59].as_secs_f64() * 1e6,
            times[113].as_secs_f64() * 1e6
        )
    }
}
