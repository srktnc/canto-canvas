//! A headless application with its own device, scene pass and fixed clock.
use canto_canvas::{
    paint::Canvas,
    ui::{Action, Pointer, Ui},
};
use std::{error::Error, time::Duration};
use wgpu::*;

fn main() -> Result<(), Box<dyn Error>> {
    let adapter = pollster::block_on(Instance::default().request_adapter(&Default::default()))?;
    let (device, queue) = pollster::block_on(adapter.request_device(&Default::default()))?;
    let target = device.create_texture(&TextureDescriptor {
        label: Some("host render target"),
        size: Extent3d {
            width: 960,
            height: 540,
            depth_or_array_layers: 1,
        },
        mip_level_count: 1,
        sample_count: 1,
        dimension: TextureDimension::D2,
        format: TextureFormat::Rgba8Unorm,
        usage: TextureUsages::RENDER_ATTACHMENT,
        view_formats: &[],
        texture_binding_view_dimension: None,
    });
    let mut canvas = Canvas::from_wgpu(&device, &queue);
    let mut hud = Ui::parse(
        include_str!("hud.ui"),
        &canto_canvas::shadcn::DARK.application(include_str!("hud.css")),
    )?;
    let scale = 2.;
    let mut playing = false;
    for (frame, input) in [Some(Pointer::Down), Some(Pointer::Up), None]
        .into_iter()
        .enumerate()
    {
        hud.try_layout(
            target.width() as f32 / scale,
            target.height() as f32 / scale,
        )?;
        // Replace these synthetic physical pointer events with host input.
        if let Some(event) = input
            && let Some(Action::Click(id)) = hud.pointer(80. / scale, 64. / scale, event)
            && id == "mode"
        {
            playing = !playing;
            hud.set_text("mode", if playing { "Pause" } else { "Play" });
            hud.try_layout(
                target.width() as f32 / scale,
                target.height() as f32 / scale,
            )?;
        }
        let mut encoder = device.create_command_encoder(&Default::default());
        let background = if playing { Color::BLUE } else { Color::BLACK };
        encoder.begin_render_pass(&RenderPassDescriptor {
            color_attachments: &[Some(RenderPassColorAttachment {
                view: &target.create_view(&Default::default()),
                depth_slice: None,
                resolve_target: None,
                ops: Operations {
                    load: LoadOp::Clear(background),
                    store: StoreOp::Store,
                },
            })],
            ..Default::default()
        });
        queue.submit([encoder.finish()]);
        canvas.overlay(&target, scale, |c, _| {
            hud.draw_at(c, Duration::from_secs_f64(frame as f64 / 60.), |_, _| {});
        })?;
        // A windowed host would present here.
    }
    device.poll(PollType::wait_indefinitely())?;
    assert!(playing);
    println!("Three host frames completed. HUD action switched playback on.");
    Ok(())
}
