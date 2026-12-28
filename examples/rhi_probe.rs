//! Offscreen primitive probe. Run from the workspace root before the Metal probe.
use canto_canvas::{paint::Canvas, shader::Viewport3D, window::Gpu};
use canto_render::Boxes;
use std::{fs, time::Instant};

fn main() {
    let mut desc = wgpu::InstanceDescriptor::new_without_display_handle();
    let requested = std::env::args().nth(1);
    desc.backends = match requested.as_deref() {
        Some("vulkan") => wgpu::Backends::VULKAN,
        Some("dx12") => wgpu::Backends::DX12,
        Some("metal") => wgpu::Backends::METAL,
        None => desc.backends,
        _ => panic!("expected metal, vulkan or dx12"),
    };
    let (g, adapter) = Gpu::new(&wgpu::Instance::new(desc), None);
    eprintln!("{:?}", adapter.get_info());
    let mut canvas = Canvas::new(&g);
    let surface = Viewport3D::new(&g, &mut canvas, "probe", [1280, 800]).unwrap();
    let target = surface.texture();
    fs::create_dir_all("target/sprint").unwrap();
    let sx = 2. / 1280.;
    let sy = -2. / 800.;
    for case in ["static", "group", "tiles"] {
        let mut first = Vec::new();
        let mut boxes = Boxes::default();
        let mut samples = Vec::with_capacity(120);
        for frame in 0..140 {
            let start = Instant::now();
            let key =
                (case != "tiles").then_some((1, 0, 1280, 800, 1f32.to_bits(), target.format()));
            let reuse = boxes.select(key);
            if !reuse {
                for i in 0..1000 {
                    let x = (53 + i % 40 * 30) as f32;
                    let y = 61.5
                        + (i / 40 * 27) as f32
                        + if case == "tiles" {
                            ((frame + i) % 13) as f32
                        } else {
                            0.
                        };
                    boxes.push(
                        [
                            x * sx - 1.,
                            y * sy + 1.,
                            13.,
                            11.5,
                            sx,
                            0.,
                            0.,
                            sy,
                            5.,
                            0.,
                            0.2,
                            0.6,
                            1.,
                            1.,
                            0.,
                            0.,
                            0.,
                            0.,
                        ]
                        .map(f32::to_ne_bytes),
                    );
                }
            }
            let offset = if case == "group" {
                [(frame % 13) as f32 * sx, 0.]
            } else {
                [0.; 2]
            };
            let (_, commands) = boxes.draw(
                &g.device,
                &g.queue,
                target,
                [0, 0, 1280, 800],
                offset,
                (reuse, true),
            );
            g.queue.submit([commands]);
            g.device.poll(wgpu::PollType::wait_indefinitely()).unwrap();
            let elapsed = start.elapsed().as_secs_f64() * 1000.;
            if frame >= 20 {
                samples.push(elapsed);
            }
            if matches!(frame, 0 | 13 | 19) {
                let pixels = surface.read_rgba(&g).unwrap();
                assert_eq!(pixels.len(), 1280 * 800 * 4);
                assert_eq!(&pixels[..4], &[0, 0, 0, 255]);
                let center = (70 * 1280 + 53) * 4;
                assert_eq!(&pixels[center..center + 4], &[51, 153, 255, 255]);
                if frame == 0 {
                    first.clone_from(&pixels);
                } else {
                    assert_eq!(first == pixels, frame == 13 || case == "static");
                }
                fs::write(format!("target/sprint/wgpu-{case}-{frame}.rgba"), pixels).unwrap();
            }
        }
        samples.sort_by(f64::total_cmp);
        println!("wgpu,{case},{:.6},{:.6}", samples[59], samples[113]);
    }
}
