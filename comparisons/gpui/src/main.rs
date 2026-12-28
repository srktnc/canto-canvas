//! Exercise the public GPUI Metal headless primitive API, with a fence every frame.
use gpui::{
    Bounds, ContentMask, Corners, DevicePixels, PlatformHeadlessRenderer, Quad, ScaledPixels as Px,
    Scene, point, rgb, size,
};
use gpui_platform_apple::metal_renderer::MetalHeadlessRenderer;
use std::time::Instant;
fn main() {
    let mut renderer = MetalHeadlessRenderer::new().unwrap();
    let dim = size(DevicePixels(1280), DevicePixels(800));
    let full = Bounds {
        origin: point(Px(0.), Px(0.)),
        size: size(Px(1280.), Px(800.)),
    };
    let mut scene = Scene::default();
    for count in [100, 1000] {
        for kind in ["Static", "Group", "Tiles"] {
            let mut times = Vec::with_capacity(120);
            for frame in [0usize, 60].into_iter().chain(100..240) {
                let start = Instant::now();
                scene.clear();
                scene.insert_primitive(Quad {
                    bounds: full,
                    content_mask: ContentMask { bounds: full },
                    background: rgb(0).into(),
                    ..Default::default()
                });
                let dy = 12. * (1. - (frame % 120).abs_diff(60) as f32 / 60.);
                for i in 0..count {
                    let offset = match kind {
                        "Static" => 0.,
                        "Tiles" if i % 2 == 1 => 12. - dy,
                        _ => dy,
                    };
                    let bounds = Bounds {
                        origin: point(
                            Px((40 + i % 40 * 30) as f32),
                            Px((50 + i / 40 * 27) as f32 + offset),
                        ),
                        size: size(Px(26.), Px(23.)),
                    };
                    scene.insert_primitive(Quad {
                        bounds,
                        content_mask: ContentMask { bounds: full },
                        background: rgb(0xae99ff).into(),
                        corner_radii: Corners::all(Px(5.)),
                        ..Default::default()
                    });
                }
                scene.finish();
                renderer.render_scene(&scene, dim).unwrap();
                renderer.take_gpu_stats().unwrap();
                let elapsed = start.elapsed();
                if frame >= 120 {
                    times.push(elapsed)
                }
                if frame <= 60 {
                    let image = renderer.render_scene_to_image(&scene, dim).unwrap();
                    image
                        .save(format!("target/sprint/gpui-{count}-{kind}-{frame}.png"))
                        .unwrap();
                }
            }
            times.sort_unstable();
            println!(
                "{count},{kind},gpui,{:.3},{:.3}",
                times[59].as_secs_f64() * 1000.,
                times[113].as_secs_f64() * 1000.
            );
        }
    }
}
