//! Matched forced-redraw microbenchmark. See ../README.md for scope and caveats.
use canto_canvas::{
    paint::{Canvas, Color, Paint, Rect},
    ui::Ui,
    window::Gpu,
};
use egui_wgpu::{Renderer, ScreenDescriptor, wgpu as w30};
use std::{
    path::PathBuf,
    time::{Duration, Instant},
};

const W: u32 = 1280;
const H: u32 = 800;
const WARMUP: usize = 20;
const N: usize = 120;
#[cfg(all(feature = "skia", target_os = "macos"))]
mod skia;
#[cfg(feature = "vello")]
mod vello;
const LABELS: &[&str] = &[
    "canto-ui",
    "canto-canvas",
    "egui",
    "canto-vector",
    #[cfg(feature = "vello")]
    "vello-gpu",
    #[cfg(all(feature = "skia", target_os = "macos"))]
    "skia-graphite",
];

#[derive(Debug, Copy, Clone)]
enum Scene {
    Static,
    Group,
    Tiles,
}

impl Scene {
    fn ui(self, count: usize) -> Ui {
        let xml = format!(
            "<Window><Grid>{}</Grid></Window>",
            r#"<Box/><Box class="reverse"/>"#.repeat(count / 2)
        );
        let animation = match self {
            Self::Static => "",
            Self::Group => "Grid { animation: slide 1s linear infinite alternate; }",
            Self::Tiles => {
                "Box { animation: slide 1s linear infinite alternate; } .reverse { animation-direction: alternate-reverse; }"
            }
        };
        let mut css = String::from("
            Window {padding:50px 40px}
            Grid { display:grid; grid-template-columns:repeat(40,26px); grid-auto-rows:23px; gap:4px; }
            Box { background:#ae99ff; border-radius:5px; }
            @keyframes slide { from {transform:translateY(0px)} to {transform:translateY(12px)} }
        ");
        css.push_str(animation);
        let mut ui = Ui::parse(&xml, &css).unwrap();
        ui.try_layout(W as f32, H as f32).unwrap();
        ui
    }

    fn tiles(self, count: usize, frame: usize, mut draw: impl FnMut(f32, f32)) {
        let dy = 12. * (1. - (frame % N).abs_diff(60) as f32 / 60.);
        for i in 0..count {
            let offset = match self {
                Self::Static => 0.,
                Self::Tiles if i % 2 == 1 => 12. - dy,
                _ => dy,
            };
            draw(
                (40 + i % 40 * 30) as f32,
                (50 + i / 40 * 27) as f32 + offset,
            );
        }
    }
}

struct Egui {
    gpu: w30::Device,
    queue: w30::Queue,
    target: w30::Texture,
    ctx: egui::Context,
    renderer: Renderer,
}

impl Egui {
    fn new(reference: &wgpu::AdapterInfo) -> Self {
        let instance = w30::Instance::default();
        let adapter = pollster::block_on(instance.request_adapter(&Default::default())).unwrap();
        let info = adapter.get_info();
        assert_eq!(reference.name, info.name);
        assert_eq!(
            (reference.vendor, reference.device),
            (info.vendor, info.device)
        );
        assert_eq!(
            format!("{:?}", reference.backend),
            format!("{:?}", info.backend)
        );
        let (gpu, queue) = pollster::block_on(adapter.request_device(&Default::default())).unwrap();
        let target = gpu.create_texture(&w30::TextureDescriptor {
            label: None,
            size: w30::Extent3d {
                width: W,
                height: H,
                depth_or_array_layers: 1,
            },
            mip_level_count: 1,
            sample_count: 1,
            dimension: w30::TextureDimension::D2,
            format: w30::TextureFormat::Rgba8Unorm,
            view_formats: &[],
            usage: w30::TextureUsages::RENDER_ATTACHMENT | w30::TextureUsages::COPY_SRC,
        });
        let ctx = egui::Context::default();
        ctx.tessellation_options_mut(|o| o.round_rects_to_pixels = false);
        let renderer = Renderer::new(
            &gpu,
            target.format(),
            egui_wgpu::RendererOptions {
                dithering: false,
                ..Default::default()
            },
        );
        Self {
            gpu,
            queue,
            target,
            ctx,
            renderer,
        }
    }

    fn draw(&mut self, scene: Scene, count: usize, frame: usize) {
        let input = egui::RawInput {
            screen_rect: Some(egui::Rect::from_min_size(
                egui::Pos2::ZERO,
                egui::vec2(W as f32, H as f32),
            )),
            ..Default::default()
        };
        let output = self.ctx.run_pass(input, |ctx| {
            let painter = ctx.layer_painter(egui::LayerId::background());
            scene.tiles(count, frame, |x, y| {
                painter.rect_filled(
                    egui::Rect::from_min_size(egui::pos2(x, y), egui::vec2(26., 23.)),
                    5,
                    egui::Color32::from_rgb(174, 153, 255),
                );
            });
        });
        let screen = ScreenDescriptor {
            size_in_pixels: [W, H],
            pixels_per_point: output.pixels_per_point,
        };
        let jobs = self.ctx.tessellate(output.shapes, output.pixels_per_point);
        for (id, deltas) in &output.textures_delta.set {
            for delta in deltas {
                self.renderer
                    .update_texture(&self.gpu, &self.queue, *id, delta);
            }
        }
        let mut encoder = self.gpu.create_command_encoder(&Default::default());
        let mut commands =
            self.renderer
                .update_buffers(&self.gpu, &self.queue, &mut encoder, &jobs, &screen);
        {
            let view = self.target.create_view(&Default::default());
            let pass = encoder.begin_render_pass(&w30::RenderPassDescriptor {
                color_attachments: &[Some(w30::RenderPassColorAttachment {
                    view: &view,
                    resolve_target: None,
                    depth_slice: None,
                    ops: w30::Operations {
                        load: w30::LoadOp::Clear(w30::Color::BLACK),
                        store: w30::StoreOp::Store,
                    },
                })],
                ..Default::default()
            });
            self.renderer
                .render(&mut pass.forget_lifetime(), &jobs, &screen);
        }
        commands.push(encoder.finish());
        self.queue.submit(commands);
        for id in &output.textures_delta.free {
            self.renderer.free_texture(id);
        }
        self.gpu.poll(w30::PollType::wait_indefinitely()).unwrap();
    }
}

// Texture and buffer types belong to different wgpu versions. Only called before timing.
macro_rules! pixels {
    ($api:ident,$device:expr,$queue:expr,$texture:expr) => {{
        let buffer = $device.create_buffer(&$api::BufferDescriptor {
            label: None,
            size: (W * H * 4) as u64,
            mapped_at_creation: false,
            usage: $api::BufferUsages::COPY_DST | $api::BufferUsages::MAP_READ,
        });
        let mut encoder = $device.create_command_encoder(&Default::default());
        encoder.copy_texture_to_buffer(
            $texture.as_image_copy(),
            $api::TexelCopyBufferInfo {
                buffer: &buffer,
                layout: $api::TexelCopyBufferLayout {
                    offset: 0,
                    bytes_per_row: Some(W * 4),
                    rows_per_image: Some(H),
                },
            },
            $texture.size(),
        );
        $queue.submit([encoder.finish()]);
        let slice = buffer.slice(..);
        slice.map_async($api::MapMode::Read, |result| result.unwrap());
        $device.poll($api::PollType::wait_indefinitely()).unwrap();
        slice.get_mapped_range().unwrap().to_vec()
    }};
}

fn check(image: &[u8], scene: Scene, count: usize, frame: usize) {
    let pixel = |x, y| {
        let i = 4 * (y * W as usize + x);
        &image[i..i + 4]
    };
    let mut checked = 0;
    scene.tiles(count, frame, |x, y| {
        let (x, y) = (x as usize, y as usize);
        for (dx, dy) in [(13, 11), (13, 1), (13, 21), (1, 11), (24, 11)] {
            assert_eq!(
                pixel(x + dx, y + dy),
                [174, 153, 255, 255],
                "tile {checked} at {x},{y}"
            );
        }
        for (dx, dy) in [(0, 0), (27, 11), (13, 24)] {
            assert_eq!(
                pixel(x + dx, y + dy),
                [0, 0, 0, 255],
                "gap by tile {checked} at {x},{y}"
            );
        }
        checked += 1;
    });
    let area = image
        .as_chunks::<4>()
        .0
        .iter()
        .filter(|px| px[2] > 127)
        .count();
    assert_eq!(checked, count);
    // 26×23 minus the four radius-5 corners is about 577 pixels per tile.
    assert!(
        (565 * count..=590 * count).contains(&area),
        "unexpected coverage {area}"
    );
}

fn main() {
    let captures = std::env::args_os().nth(1).map(PathBuf::from);
    if let Some(path) = &captures {
        std::fs::create_dir_all(path).unwrap();
    }
    let (gpu, adapter) = Gpu::new(&wgpu::Instance::default(), None);
    let info = adapter.get_info();
    let mut egui = Egui::new(&info);
    #[cfg(feature = "vello")]
    let mut vello = vello::Vello::new(&egui);
    #[cfg(all(feature = "skia", target_os = "macos"))]
    let mut graphite = skia::Graphite::new(&info.name);
    let mut canvas = Canvas::new(&gpu);
    let target = gpu.device.create_texture(&wgpu::TextureDescriptor {
        label: None,
        size: wgpu::Extent3d {
            width: W,
            height: H,
            depth_or_array_layers: 1,
        },
        mip_level_count: 1,
        sample_count: 1,
        dimension: wgpu::TextureDimension::D2,
        format: wgpu::TextureFormat::Rgba8Unorm,
        usage: wgpu::TextureUsages::RENDER_ATTACHMENT | wgpu::TextureUsages::COPY_SRC,
        view_formats: &[],
        texture_binding_view_dimension: None,
    });
    if std::env::var_os("CANTO_READBACK").is_some() {
        for count in [100, 1000] {
            for scene in [Scene::Static, Scene::Group, Scene::Tiles] {
                let mut ui = scene.ui(count);
                let mut times = Vec::with_capacity(N);
                for frame in [0, 60].into_iter().chain(N - WARMUP..2 * N) {
                    let start = Instant::now();
                    canvas.frame(&gpu, &target, 1., |c, _| {
                        ui.draw_at(c, Duration::from_secs_f64(frame as f64 / 60.), |_, _| {})
                    });
                    let image = pixels!(wgpu, gpu.device, gpu.queue, target);
                    let elapsed = start.elapsed();
                    if frame <= 60 {
                        check(&image, scene, count, frame)
                    }
                    if frame >= N {
                        times.push(elapsed)
                    }
                }
                times.sort_unstable();
                println!(
                    "{count},{scene:?},canto-readback,{:.3},{:.3}",
                    times[59].as_secs_f64() * 1000.,
                    times[113].as_secs_f64() * 1000.
                );
            }
        }
        return;
    }
    let paint = Paint::color(Color::rgb(174, 153, 255));
    println!(
        "{} / {:?} · {W}x{H} RGBA8 1x · {WARMUP} warmups + {N} samples",
        info.name, info.backend
    );
    println!("Wall ms per forced frame, including GPU wait. No presentation or timed readback.");
    println!("tiles,scene,path,p50_ms,p95_ms");
    for count in [100, 1000] {
        for scene in [Scene::Static, Scene::Group, Scene::Tiles] {
            let mut ui = scene.ui(count);
            let mut reference = scene.ui(count);
            let mut times = [[Duration::ZERO; N]; LABELS.len()];
            // Verify two motion endpoints, then warm the same pipelines before sampling.
            for frame in [0, 60].into_iter().chain(N - WARMUP..2 * N) {
                for order in 0..LABELS.len() {
                    let path = (frame + order) % LABELS.len();
                    canvas.set_batching(path != 3);
                    let start = Instant::now();
                    match LABELS[path] {
                        "egui" => egui.draw(scene, count, frame),
                        #[cfg(feature = "vello")]
                        "vello-gpu" => vello.draw(&egui, scene, count, frame),
                        #[cfg(all(feature = "skia", target_os = "macos"))]
                        "skia-graphite" => graphite.draw(scene, count, frame),
                        _ => {
                            canvas.frame(&gpu, &target, 1., |c, _| {
                                if path == 0 || path == 3 {
                                    let view = if path == 0 { &mut ui } else { &mut reference };
                                    view.draw_at(
                                        c,
                                        Duration::from_secs_f64(frame as f64 / 60.),
                                        |_, _| {},
                                    );
                                } else {
                                    scene.tiles(count, frame, |x, y| {
                                        c.rect(Rect::new(x, y, 26., 23.), 5., &paint)
                                    });
                                }
                            });
                            gpu.device
                                .poll(wgpu::PollType::wait_indefinitely())
                                .unwrap();
                        }
                    }
                    let elapsed = start.elapsed();
                    if frame >= N {
                        times[path][frame - N] = elapsed;
                    }
                    if frame <= 60 {
                        if path == 0 {
                            let stats = canvas.batch_stats();
                            assert_eq!((stats.instances, stats.draws), (count, 1));
                        } else if path == 3 {
                            assert_eq!(canvas.batch_stats().instances, 0)
                        }
                        let image = match LABELS[path] {
                            "egui" | "vello-gpu" => pixels!(w30, egui.gpu, egui.queue, egui.target),
                            #[cfg(all(feature = "skia", target_os = "macos"))]
                            "skia-graphite" => graphite.pixels(),
                            _ => pixels!(wgpu, gpu.device, gpu.queue, target),
                        };
                        if frame == 60
                            && let Some(dir) = &captures
                        {
                            let file = std::fs::File::create(
                                dir.join(format!("{}-{count}-{scene:?}.png", LABELS[path])),
                            )
                            .unwrap();
                            let mut png = png::Encoder::new(file, W, H);
                            png.set_color(png::ColorType::Rgba);
                            png.write_header()
                                .unwrap()
                                .write_image_data(&image)
                                .unwrap();
                        }
                        check(&image, scene, count, frame);
                    }
                }
            }
            for (label, mut samples) in LABELS.iter().zip(times) {
                samples.sort_unstable();
                let ms = |pct: usize| samples[(pct * N).div_ceil(100) - 1].as_secs_f64() * 1000.;
                println!("{count},{scene:?},{label},{:.3},{:.3}", ms(50), ms(95));
            }
        }
    }
}
