//! Render a selected glTF clip without an OS window or live input.
use crate::{model, viewer::Viewer};
use canto_canvas::{AnimationExport, window::Gpu};
use canto_host::Result;
use std::{ffi::OsString, path::Path};
use wgpu::*;

pub fn run(args: Vec<OsString>) -> Result<()> {
    let [source, output, options @ ..] = args.as_slice() else {
        return Err(
            "usage: --export MODEL.glb NEW.png [--clip 0] [--fps 30] [--size 960x540] [--camera 0.4,0.25,3]".into(),
        );
    };
    let file = Path::new(output);
    if !matches!(
        file.extension().and_then(|s| s.to_str()),
        Some("png" | "apng")
    ) {
        return Err("expected a new .png or .apng file".into());
    }
    let (mut clip, mut rate, mut size) = (None, None, None);
    let mut camera = None;
    let (pairs, tail) = options.as_chunks::<2>();
    if !tail.is_empty() {
        return Err("missing option value".into());
    }
    for [key, value] in pairs {
        let v = value.to_str().ok_or("invalid export option")?;
        match key.to_str() {
            Some("--clip") if clip.is_none() => clip = Some(v.parse::<usize>()?),
            Some("--fps") if rate.is_none() => rate = Some(v.parse::<u16>()?),
            Some("--camera") if camera.is_none() => {
                let mut angles = v.split(',');
                let mut parse = || -> Result<f32> {
                    Ok(angles
                        .next()
                        .ok_or("expected yaw,pitch,distance")?
                        .parse()?)
                };
                let (yaw, pitch, distance) = (parse()?, parse()?, parse()?);
                if angles.next().is_some()
                    || !yaw.is_finite()
                    || !(-1.5..=1.5).contains(&pitch)
                    || !(1.2..=12.).contains(&distance)
                {
                    return Err("camera outside interactive range".into());
                }
                camera = Some((yaw, pitch, distance));
            }
            Some("--size") if size.is_none() => {
                let (w, h) = v.split_once('x').ok_or("expected WIDTHxHEIGHT")?;
                size = Some((w.parse::<u32>()?, h.parse::<u32>()?));
            }
            _ => return Err(format!("unknown or repeated option {key:?}").into()),
        }
    }
    let (width, height) = size.unwrap_or((960, 540));
    let fps = rate.unwrap_or(30);
    if !(1..=240).contains(&fps)
        || width.min(height) == 0
        || width.max(height) > 8192
        || width * height > 16_777_216
    {
        return Err("invalid dimensions or frame rate".into());
    }
    let mut scene = model::load(Path::new(source))?;
    let index = clip.unwrap_or(0);
    let duration = scene
        .rig
        .as_mut()
        .ok_or("no animation clips")?
        .select_clip(index)?;
    let frames = (duration * f32::from(fps)).ceil() as u32;
    if !(1..=36_000).contains(&frames) {
        return Err("clip must yield 1 to 36000 frames".into());
    }
    let (gpu, _) = Gpu::try_new(&Instance::default(), None)?;
    let mut viewer = Viewer::new(&gpu.device, &gpu.queue, TextureFormat::Rgba8Unorm, scene);
    if let Some((yaw, pitch, distance)) = camera {
        viewer.yaw = yaw;
        viewer.pitch = pitch;
        viewer.distance = distance;
    }
    AnimationExport {
        width,
        height,
        frames,
        fps,
    }
    .write_new(&gpu, file, |target, time| {
        viewer.seek_export(time.as_secs_f32());
        let mut encoder = gpu.device.create_command_encoder(&Default::default());
        encoder.begin_render_pass(&RenderPassDescriptor {
            color_attachments: &[Some(RenderPassColorAttachment {
                view: &target.create_view(&Default::default()),
                depth_slice: None,
                resolve_target: None,
                ops: Operations {
                    load: LoadOp::Clear(Color {
                        r: 10. / 255.,
                        g: 20. / 255.,
                        b: 36. / 255.,
                        a: 1.,
                    }),
                    store: StoreOp::Store,
                },
            })],
            ..Default::default()
        });
        viewer.draw(&gpu.device, &gpu.queue, &mut encoder, target, false);
        gpu.queue.submit([encoder.finish()]);
        Ok(())
    })?;
    println!(
        "{} · clip {index} · {frames} frames at {fps} fps · {width}x{height}",
        file.display()
    );
    Ok(())
}
