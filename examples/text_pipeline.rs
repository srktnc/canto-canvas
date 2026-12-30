use canto_canvas::{paint::SANS_FONT, text::OutlineFace};
use std::{hint::black_box, time::Instant};
fn measure(name: &str, mut run: impl FnMut()) {
    let mut ns = Vec::new();
    for i in 0..110 {
        let start = Instant::now();
        run();
        if i >= 10 {
            ns.push(start.elapsed().as_nanos());
        }
    }
    ns.sort_unstable();
    println!("{name},{},{}", ns[49], ns[94]);
}
fn main() {
    println!("case,p50_ns,p95_ns");
    let face = OutlineFace::parse(SANS_FONT, 0).unwrap();
    let line = "İstanbul · office";
    let run = face.shape(line, 18.).unwrap();
    assert!(run.advance > 0. && run.glyphs.iter().all(|g| line.is_char_boundary(g.cluster)));
    let glyph = run.glyphs[0].glyph;
    assert!(
        face.coverage(glyph, 18.)
            .unwrap()
            .alpha
            .iter()
            .any(|a| *a > 0)
    );
    measure("shape", || {
        black_box(face.shape(line, 18.).unwrap());
    });
    measure("mask", || {
        black_box(face.coverage(glyph, 18.).unwrap());
    });
    let faces = [
        OutlineFace::parse(canto_canvas::paint::SERIF_FONT, 0).unwrap(),
        OutlineFace::parse(SANS_FONT, 0).unwrap(),
    ];
    measure("fallback", || {
        black_box(
            canto_canvas::text::shape_paragraph(&faces, "Latin π e\u{301} אבג", 18.).unwrap(),
        );
    });
    let mut cache =
        canto_canvas::text::ShapeCache::new(OutlineFace::parse(SANS_FONT, 0).unwrap(), 64);
    let run = cache.shape(line, 18.).unwrap();
    measure("cached", || {
        assert!(std::sync::Arc::ptr_eq(
            &run,
            &cache.shape(line, 18.).unwrap()
        ));
    });
    let g = face.shape("A", 18.).unwrap().glyphs[0].glyph;
    let field = face.distance_field(g, 18., 4).unwrap();
    assert!(field.rgb.iter().any(|c| c[0] != c[1]));
    assert!(
        field
            .rgb
            .iter()
            .any(|c| c.iter().filter(|v| **v > 127).count() >= 2)
    );
    measure("distance_field", || {
        black_box(face.distance_field(g, 18., 4).unwrap());
    });
    let heavy = OutlineFace::parse(SANS_FONT, 0)
        .unwrap()
        .with_axis(*b"wght", 800.)
        .unwrap();
    assert_ne!(
        face.coverage(g, 18.).unwrap().alpha,
        heavy.coverage(g, 18.).unwrap().alpha
    );
    measure("weight800", || {
        black_box(heavy.shape(line, 18.).unwrap());
    });
    use canto_canvas::ui::text::{Paragraph, RichEditor, SpanStyle};
    let mut p = Paragraph::new();
    p.push_text("可X", SpanStyle::default());
    let editor = RichEditor::new(p, 4).unwrap();
    measure("ime_preview", || {
        black_box(editor.preedit(3..4, "日本", Some(0..3)).unwrap());
    });
}
