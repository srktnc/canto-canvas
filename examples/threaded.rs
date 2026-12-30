//! Render to a host texture while keeping non-Send UI state on the render thread.
use canto_canvas::{
    paint::Canvas,
    ui::Ui,
    window::{Gpu, RenderWorker},
};
use std::time::Duration;
fn main() -> Result<(), Box<dyn std::error::Error>> {
    let (gpu, _) = Gpu::new(&wgpu::Instance::default(), None);
    let target = gpu.device.create_texture(&wgpu::TextureDescriptor {
        label: Some("threaded target"),
        size: wgpu::Extent3d {
            width: 640,
            height: 360,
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
    let worker = RenderWorker::spawn(move || {
        let mut canvas = Canvas::new(&gpu);
        let mut ui = Ui::parse(
            include_str!("host/hud.ui"),
            &canto_canvas::shadcn::DARK.application(include_str!("host/hud.css")),
        )
        .unwrap();
        move |(texture, time): (wgpu::Texture, Duration)| {
            canvas.frame(&gpu, &texture, 1., |c, r| {
                ui.layout(r.w, r.h);
                ui.draw_at(c, time, |_, _| {});
            });
            texture
        }
    })?;
    let result = worker.submit((target, Duration::ZERO))?;
    let completed = result.recv()?;
    println!(
        "Submitted {} × {} on the render thread",
        completed.width(),
        completed.height()
    );
    Ok(())
}
