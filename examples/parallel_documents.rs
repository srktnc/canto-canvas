fn main() {
    let xml = format!("<Root>{}</Root>", "<Box/>".repeat(256));
    let jobs: Vec<_> = (1..=8)
        .map(|i| {
            (
                xml.as_str(),
                "Box{width:12px;height:8px}",
                [400. + i as f32, 320.],
            )
        })
        .collect();
    let mut samples = Vec::new();
    for i in 0..24 {
        let t = std::time::Instant::now();
        let out = canto_canvas::ui::layout_documents(&jobs).unwrap();
        if i >= 4 {
            samples.push(t.elapsed().as_micros());
        }
        assert_eq!(out[7][0].w, 408.);
    }
    samples.sort_unstable();
    println!("documents,p50_us,p95_us\n8,{},{}", samples[9], samples[18]);
}
