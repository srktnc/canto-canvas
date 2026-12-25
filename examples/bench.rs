//! Run with cargo run --release --example bench.
//! Offscreen frame measurements include submission and a GPU completion fence.
//! The paused case explicitly redraws, so it does not estimate idle resource use.
use canto_canvas::{paint::Canvas, ui::Ui, window::Gpu};
use std::{
    hint::black_box,
    time::{Duration, Instant},
};

const WIDTH: u32 = 1280;
const HEIGHT: u32 = 800;
const WARMUP: usize = 10;
const SAMPLES: usize = 60;

const STYLE: &str = "
    Window { background: #10121a; padding: 12px; gap: 8px; }
    Header { flex-direction:row; height: 36px; align-items: center; }
    Text { width: 160px; height: 28px; font-size: 16px; }
    Grid { display:grid; grid-template-columns:repeat(40, 26px);
           grid-auto-rows: 23px; gap: 4px; animation: slide 2s linear infinite alternate; }
    Box { background: #ae99ff; border-radius: 5px; }
    @keyframes slide { from { transform:translateY(0px) } to { transform:translateY(12px) } }
";

fn fixture(count: usize) -> String {
    format!(
        "<Window><Header><Text>Canto Canvas</Text><Text>Motion</Text><Text>{count} tiles</Text></Header><Grid>{}</Grid></Window>",
        "<Box/>".repeat(count)
    )
}

fn sample<T>(label: &str, mut run: impl FnMut(usize) -> T) {
    let mut times = Vec::with_capacity(SAMPLES);
    for i in 0..WARMUP + SAMPLES {
        let start = Instant::now();
        let value = black_box(run(i));
        let elapsed = start.elapsed();
        drop(value);
        if i >= WARMUP {
            times.push(elapsed);
        }
    }
    times.sort_unstable();
    let percentile = |pct: usize| times[(pct * SAMPLES).div_ceil(100) - 1].as_secs_f64() * 1e3;
    println!(
        "{label:<36} {:>9.3} {:>9.3}",
        percentile(50),
        percentile(95)
    );
}

fn main() {
    let (gpu, adapter) = Gpu::new(&wgpu::Instance::default(), None);
    let info = adapter.get_info();
    let target = gpu.device.create_texture(&wgpu::TextureDescriptor {
        label: Some("bench"),
        size: wgpu::Extent3d {
            width: WIDTH,
            height: HEIGHT,
            depth_or_array_layers: 1,
        },
        mip_level_count: 1,
        sample_count: 1,
        dimension: wgpu::TextureDimension::D2,
        format: wgpu::TextureFormat::Rgba8Unorm,
        usage: wgpu::TextureUsages::RENDER_ATTACHMENT,
        view_formats: &[],
        texture_binding_view_dimension: None,
    });
    let mut canvas = Canvas::new(&gpu);
    println!(
        "{} / {:?}, {WIDTH}x{HEIGHT} RGBA8, 1x scale",
        info.name, info.backend
    );
    println!("{WARMUP} warmups, {SAMPLES} samples per row. Wall time in ms, nearest rank.");
    println!(
        "Frames include CPU draw, queue submission and GPU wait. No present, vsync or readback."
    );
    for count in [100, 1000] {
        let xml = fixture(count);
        let mut ui = Ui::parse(&xml, STYLE).unwrap();
        println!("\n{count} tiles, {} total nodes", ui.elements().len());
        println!("{:<36} {:>9} {:>9}", "Operation", "p50", "p95");
        sample("Ui::parse (XML + CSS + tree)", |_| {
            Ui::parse(&xml, STYLE).unwrap()
        });
        sample("Ui::layout (1px width changes)", |i| {
            ui.layout((WIDTH - i as u32 % 2) as f32, HEIGHT as f32)
        });
        for (state, css) in [
            (
                "paused",
                format!("{STYLE} Grid {{ animation-play-state: paused; }}"),
            ),
            ("running", STYLE.to_owned()),
        ] {
            let mut ui = Ui::parse(&xml, &css).unwrap();
            ui.layout(WIDTH as f32, HEIGHT as f32);
            let visible = ui
                .elements()
                .iter()
                .filter(|e| {
                    let r = e.bounds;
                    e.tag == "Box"
                        && r.w > 0.
                        && r.h > 0.
                        && r.x >= 0.
                        && r.y >= 0.
                        && r.x + r.w <= WIDTH as f32
                        && r.y + r.h + 12. <= HEIGHT as f32
                })
                .count();
            assert_eq!(visible, count);
            sample(&format!("Forced offscreen frame ({state})"), |i| {
                let t = Duration::from_secs_f64(i as f64 / 60.);
                canvas.frame(&gpu, &target, 1., |c, _| ui.draw_at(c, t, |_, _| {}));
                gpu.device
                    .poll(wgpu::PollType::wait_indefinitely())
                    .unwrap();
            });
            assert_eq!(ui.animating(), state == "running");
        }
    }
}
