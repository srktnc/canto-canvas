//! Measure a large-document insertion, analysis sync and prefix lookup.
#[cfg(feature = "code")]
fn main() {
    use canto_canvas::editor::{Analysis, Document, Language};
    use std::{hint::black_box, time::Instant};
    let text = "pub fn perform_action() {}\n".repeat(100000);
    let mut doc = Document::new(&text, true);
    let mut analysis = Analysis::new(Language::Rust).unwrap();
    analysis.sync(&doc);
    doc.move_to(doc.line_range(50000).start + 10, false);
    let mut samples = Vec::new();
    for i in 0..140 {
        let start = Instant::now();
        doc.insert("x");
        analysis.sync(&doc);
        black_box(analysis.suggestions(&doc));
        doc.delete(false);
        analysis.sync(&doc);
        let ns = start.elapsed().as_nanos();
        if i >= 20 {
            samples.push(ns)
        }
    }
    assert_eq!(doc.text(), text);
    samples.sort_unstable();
    println!("analysis,{},{}", samples[59], samples[113]);
}
#[cfg(not(feature = "code"))]
fn main() {
    eprintln!("Enable --features code")
}
