use canto_compiler::Backend;
use roxmltree::{Document, Node};
use std::{hint::black_box, time::Instant};
struct Headless;
impl Backend for Headless {
    fn scoped(css: &str, _: usize) -> Result<String, String> {
        Ok(css.to_owned())
    }
    fn theme(_: &str, css: &str) -> Result<(bool, String), String> {
        Ok((false, css.to_owned()))
    }
    fn structural(_: &str) -> Result<bool, String> {
        Ok(false)
    }
    fn validate(doc: &Document<'_>, _: &str, _: Option<bool>) -> Result<(Self, usize), String> {
        Ok((Self, doc.descendants().filter(Node::is_element).count()))
    }
    fn matching(&self, _: Node<'_, '_>) -> Vec<usize> {
        vec![]
    }
    fn generated(&self, _: Node<'_, '_>, _: bool) -> Result<Option<(Vec<usize>, String)>, String> {
        Ok(None)
    }
}
fn main() {
    let mut durations = Vec::with_capacity(500);
    let mut size = 0;
    for i in 0..600 {
        let start = Instant::now();
        let result =
            canto_rjx::compile::<Headless>(black_box(include_str!("../Welcome.rjx"))).unwrap();
        let elapsed = start.elapsed();
        size = black_box(result.rust.len());
        if i >= 100 {
            durations.push(elapsed.as_nanos());
        }
    }
    durations.sort_unstable();
    println!(
        "{},{},{},{}",
        std::env::args().nth(1).unwrap_or_default(),
        durations[249],
        durations[474],
        size
    );
}
