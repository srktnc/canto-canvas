//! CPU-only runtime snapshot timing. No GPU or presentation.
use canto_canvas::compiler::Program;
use serde_json::json;
use std::time::Instant;

fn main() {
    let xml = r#"<Component props="rows:strings, title:String"><Window><Text>{title}</Text><Button id="choose" each="row in rows" key="row" on-click="Choose">{row}</Button></Window></Component>"#;
    let mut css = String::from("Button{width:180px;height:22px}");
    for i in 0..100 {
        css.push_str(&format!(".other{i}{{width:{i}px}}"))
    }
    let program = Program::parse(xml, &css).unwrap();
    for count in [1, 100, 1000] {
        let rows: Vec<_> = (0..count).map(|n| format!("Row {n}")).collect();
        let data = json!({"rows":rows,"title":"Choices"});
        let mut times = Vec::with_capacity(120);
        for i in 0..140 {
            let start = Instant::now();
            let ui = program.render(&data, None).unwrap();
            let elapsed = start.elapsed();
            assert_eq!(ui.elements().len(), count + 2);
            if i >= 20 {
                times.push(elapsed)
            }
        }
        times.sort_unstable();
        println!(
            "{count},{:.2},{:.2}",
            times[59].as_secs_f64() * 1e6,
            times[113].as_secs_f64() * 1e6
        );
    }
}
