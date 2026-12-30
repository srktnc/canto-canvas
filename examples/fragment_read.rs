use canto_canvas::editor::Document;
fn main() {
    let mut d = Document::new(&"let title = \"İstanbul\";\n".repeat(100000), true);
    d.move_to(d.line_range(45000).start, false);
    let mut out = String::new();
    let mut times = vec![];
    for i in 0..110 {
        d.insert("x");
        let r = d.line_range(44990).start..d.line_range(45020).end;
        out.clear();
        let t = std::time::Instant::now();
        assert!(d.append_range(r.clone(), &mut out));
        if i >= 10 {
            times.push(t.elapsed().as_nanos());
        }
        assert_eq!(out.len(), r.len());
        d.delete(false);
    }
    times.sort_unstable();
    println!("lines,p50_ns,p95_ns\n31,{},{}", times[49], times[94]);
}
