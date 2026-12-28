//! Compare the same snapshot response built from a fresh or a retained program.
use canto_bridge::session::Session;
use std::{hint::black_box, time::Instant};
fn main() {
    let mount = include_str!("../session.jsonl").lines().next().unwrap();
    let mounts = [mount.to_owned(), mount.replace("false", "true")];
    let updates = [
        r#"{"op":"set","props":{"active":false}}"#,
        r#"{"op":"set","props":{"active":true}}"#,
    ];
    let mut retained = Session::default();
    assert!(!retained.request(mount).contains("\"error\""));
    let mut samples = [Vec::with_capacity(120), Vec::with_capacity(120)];
    for i in 0..140 {
        let mut outputs = [String::new(), String::new()];
        for pass in [i % 2, 1 - i % 2] {
            let start = Instant::now();
            outputs[pass] = if pass == 0 {
                Session::default().request(black_box(&mounts[i % 2]))
            } else {
                retained.request(black_box(updates[i % 2]))
            };
            let duration = start.elapsed();
            if i >= 20 {
                samples[pass].push(duration);
            }
        }
        assert_eq!(outputs[0], outputs[1]);
    }
    for (name, mut times) in ["mount", "set"].into_iter().zip(samples) {
        times.sort_unstable();
        println!(
            "{name},{:.3},{:.3}",
            times[59].as_secs_f64() * 1e6,
            times[113].as_secs_f64() * 1e6
        );
    }
}
