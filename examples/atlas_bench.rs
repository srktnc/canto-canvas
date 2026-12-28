//! Warm color-glyph rendering versus cold SVG sprite sheet creation.
use canto_canvas::{
    paint::{Atlas, Canvas, Rect},
    shader::viewport,
    ui::Ui,
    window::Gpu,
};
use std::time::Instant;

fn measure(g: &Gpu, name: &str, mut draw: impl FnMut()) {
    let mut samples = vec![];
    for i in 0..110 {
        let start = Instant::now();
        draw();
        g.device.poll(wgpu::PollType::wait_indefinitely()).unwrap();
        if i >= 10 {
            samples.push(start.elapsed());
        }
    }
    samples.sort_unstable();
    println!(
        "{name}: p50 {:.3} ms p95 {:.3} ms",
        samples[49].as_secs_f64() * 1e3,
        samples[94].as_secs_f64() * 1e3
    );
}
fn main() {
    let (gpu, adapter) = Gpu::new(&wgpu::Instance::default(), None);
    println!(
        "{} (GPU wait included, 10 warmups, 100 samples)",
        adapter.get_info().name
    );
    let mut c = Canvas::new(&gpu);
    let target = viewport(&gpu, &mut c, "output", 1024, 512).unwrap();
    let row = "<Text>😀😁😂😃😄😅😆😇😈😉😊😋😌😍😎😏🐱🐶🐷🐮🐲🐵🐰🐸🐭🐳🐟🐬🐙🐝🐛🐞</Text>";
    let mut ui=Ui::parse(&format!("<Window>{}</Window>",row.repeat(16)), "Window { flex-direction: column } Text {font-size: 28px; height: 32px; width: 1024px; color: white}").unwrap();
    ui.try_layout(1024., 512.).unwrap();
    measure(
        &gpu,
        "mixed text (512 emoji, requires a system color font)",
        || {
            c.frame(&gpu, &target, 1., |c, _| ui.draw(c, |_, _| {}));
        },
    );
    let icons: Vec<_>=(0..32).map(|i|format!(r#"<svg xmlns="http://www.w3.org/2000/svg" width="32" height="32"><circle cx="16" cy="16" r="{}" fill="red"/></svg>"#, (i+1) as f32*0.5)).collect();
    for n in [32, 256] {
        let items: Vec<_> = icons.iter().cycle().take(n).map(String::as_bytes).collect();
        measure(&gpu, &format!("SVG atlas ({n} entries, 32 unique)"), || {
            let atlas = Atlas::load(&mut c, &items).unwrap();
            c.frame(&gpu, &target, 1., |c, r| {
                c.rect(r, 0., &atlas.paint(n - 1, r, 1.).unwrap())
            });
            atlas.release(&mut c);
        });
    }

    let items: Vec<_> = icons.iter().map(String::as_bytes).collect();
    let atlas = Atlas::load(&mut c, &items).unwrap();
    let draws: Vec<_> = (0..512)
        .map(|i| {
            (
                i % 32,
                Rect::new((i % 32 * 32) as f32, (i / 32 * 32) as f32, 32., 32.),
            )
        })
        .collect();
    measure(&gpu, "512 SVG sprites (paint)", || {
        c.frame(&gpu, &target, 1., |c, _| {
            for &(i, b) in &draws {
                c.rect(b, 0., &atlas.paint(i, b, 1.).unwrap());
            }
        });
    });
    measure(&gpu, "512 SVG sprites (batch)", || {
        c.frame(&gpu, &target, 1., |c, _| {
            atlas.draw_batch(c, &draws, 1.).unwrap()
        });
    });
    atlas.release(&mut c);

    let mut circles=Ui::parse(&format!("<Grid>{}</Grid>","<Circle/>".repeat(512)),
    "Grid{display:grid;grid-template-columns:repeat(32,32px);grid-auto-rows:32px} Circle{cx:50%;cy:50%;r:14px;fill:#ae99ff}").unwrap();
    circles.try_layout(1024., 512.).unwrap();
    for batch in [false, true] {
        c.set_batching(batch);
        measure(
            &gpu,
            if batch {
                "512 circles (GPU SDF)"
            } else {
                "512 circles (vector path)"
            },
            || {
                c.frame(&gpu, &target, 1., |c, _| circles.draw(c, |_, _| {}));
            },
        );
        assert_eq!(c.batch_stats().instances, if batch { 512 } else { 0 });
    }
}
