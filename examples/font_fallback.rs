//! Optional local fonts. Accept additional font files on any platform.
use canto_canvas::{
    paint::SANS_FONT,
    text::{OutlineFace, shape_paragraph},
};
use std::time::Instant;
fn main() {
    let mut paths: Vec<_> = std::env::args().skip(1).collect();
    if cfg!(target_os = "macos") && paths.is_empty() {
        paths.extend(
            [
                "/System/Library/Fonts/GeezaPro.ttc",
                "/System/Library/Fonts/Supplemental/Arial Unicode.ttf",
                "/System/Library/Fonts/Hiragino Sans GB.ttc",
                "/System/Library/Fonts/Apple Color Emoji.ttc",
            ]
            .map(str::to_owned),
        );
    }
    let fonts: Vec<_> = paths.iter().filter_map(|p| std::fs::read(p).ok()).collect();
    let mut faces = vec![OutlineFace::parse(SANS_FONT, 0).unwrap()];
    faces.extend(fonts.iter().filter_map(|font| OutlineFace::parse(font, 0)));
    println!("case,faces,missing,p50_ns,p95_ns");
    for (name, text, rtl) in [
        ("arabic", "مرحبا", true),
        ("hebrew", "שלום", true),
        ("cjk", "東京中文", false),
        ("emoji", "👩‍💻", false),
        ("mixed", "İstanbul אבג e\u{301} 🌱", true),
    ] {
        let mut times = Vec::new();
        let mut missing = 0;
        for i in 0..110 {
            let t = Instant::now();
            let runs = shape_paragraph(&faces, text, 16.).unwrap();
            if i >= 10 {
                times.push(t.elapsed().as_nanos());
            }
            assert_eq!(runs.iter().any(|r| r.rtl), rtl);
            assert_eq!(
                runs.iter().map(|r| r.source.len()).sum::<usize>(),
                text.len()
            );
            let mut count = 0;
            for r in &runs {
                let part = &text[r.source.clone()];
                for g in &r.run.glyphs {
                    assert!(part.is_char_boundary(g.cluster));
                    count += usize::from(g.glyph == 0);
                }
            }
            missing = count;
        }
        times.sort_unstable();
        println!(
            "{name},{},{missing},{},{}",
            faces.len(),
            times[49],
            times[94]
        );
    }
}
