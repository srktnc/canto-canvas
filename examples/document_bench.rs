//! Exercise Document's public byte-offset API with edits and viewport reads.
use canto_canvas::editor::Document;
use std::{hint::black_box, time::Instant};
fn main() {
    println!("case,p50_ns,p95_ns");
    for n in [100, 10000, 100000] {
        let line = "let title = \"İstanbul\"; // editor\n";
        let source = line.repeat(n);
        for case in ["middle", "newline", "viewport", "tail"] {
            let mut doc = Document::new(&source, true);
            let mut times = Vec::new();
            for i in 0..720 {
                let row = if case == "middle" {
                    n / 2
                } else {
                    (i * 6173) % (n - 31)
                };
                let pos = if case == "tail" {
                    source.len()
                } else {
                    row * line.len() + 4
                };
                let value = if case == "newline" || (case == "viewport" && i % 40 == 0) {
                    "\n"
                } else {
                    "ş"
                };
                let start = Instant::now();
                doc.move_to(pos, false);
                doc.insert(value);
                if case == "viewport" {
                    for j in row..row + 30 {
                        black_box(doc.line(j));
                    }
                }
                doc.delete(false);
                let elapsed = start.elapsed();
                if i >= 320 {
                    times.push(elapsed.as_nanos());
                }
            }
            assert_eq!(doc.text(), source);
            times.sort_unstable();
            println!("{case}_{n},{},{}", times[199], times[379]);
        }
    }
}
