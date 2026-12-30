//! GPU resource counters and synchronized frame timing. Use --timestamps to
//! request isolated render-pass durations on adapters with valid timestamp pairs.
use canto_canvas::{paint::Canvas, ui::Ui, window::Gpu};
use std::time::Duration;
use wgpu::*;
fn main() -> Result<(), Box<dyn std::error::Error>> {
    let adapter = pollster::block_on(Instance::default().request_adapter(&Default::default()))?;
    let csv = std::env::args().any(|s| s == "--csv");
    if csv {
        println!("frame,cpu_submit_ns,completion_wait_ns,box_pass_ms,uploaded_bytes,reused");
    }
    let raw = std::env::args().any(|s| s == "--timestamps");
    let (device, queue) = pollster::block_on(adapter.request_device(&DeviceDescriptor {
        required_features: if raw {
            Features::TIMESTAMP_QUERY
        } else {
            Features::empty()
        },
        ..Default::default()
    }))?;
    let gpu = Gpu { device, queue };
    let target = gpu.device.create_texture(&TextureDescriptor {
        label: Some("Canto profile"),
        size: Extent3d {
            width: 1280,
            height: 800,
            depth_or_array_layers: 1,
        },
        dimension: TextureDimension::D2,
        format: TextureFormat::Rgba8Unorm,
        mip_level_count: 1,
        sample_count: 1,
        usage: TextureUsages::RENDER_ATTACHMENT,
        view_formats: &[],
        texture_binding_view_dimension: None,
    });
    let queries = raw.then(|| {
        gpu.device.create_query_set(&QuerySetDescriptor {
            label: Some("box pass"),
            ty: QueryType::Timestamp,
            count: 2,
        })
    });
    let buffer = |usage| {
        gpu.device.create_buffer(&BufferDescriptor {
            label: None,
            size: 16,
            usage,
            mapped_at_creation: false,
        })
    };
    let resolve = buffer(BufferUsages::QUERY_RESOLVE | BufferUsages::COPY_SRC);
    let staging = buffer(BufferUsages::MAP_READ | BufferUsages::COPY_DST);
    let mut canvas = Canvas::new(&gpu);
    let mut ui=Ui::parse(&format!("<Window><Grid>{}</Grid></Window>","<Box/>".repeat(1000)),
        "Grid{display:grid;grid-template-columns:repeat(40,26px);grid-auto-rows:23px;gap:4px;animation:move 2s linear infinite alternate}
        Box{background:#ae99ff;border-radius:5px}@keyframes move{to{transform:translateY(12px)}}")?;
    ui.try_layout(1280., 800.)?;
    let mut times = vec![];
    let mut frames = vec![];
    for i in 0..140 {
        if let Some(q) = &queries {
            canvas.timestamp_next_batch(q, &resolve);
        }
        let tick = std::time::Instant::now();
        canvas.frame(&gpu, &target, 1., |c, _| {
            ui.draw_at(c, Duration::from_secs_f64(i as f64 / 60.), |_, _| {})
        });
        let encoded = tick.elapsed();
        let mut pass_time = None;
        assert_eq!(canvas.batch_stats().draws, 1);
        gpu.device.poll(PollType::wait_indefinitely())?;
        let elapsed = tick.elapsed();
        if i >= 20 {
            frames.push(elapsed.as_secs_f64() * 1000.);
        }
        if raw {
            let mut cmd = gpu.device.create_command_encoder(&Default::default());

            cmd.copy_buffer_to_buffer(&resolve, 0, &staging, 0, 16);
            gpu.queue.submit([cmd.finish()]);
            let slice = staging.slice(..);
            let (tx, rx) = std::sync::mpsc::channel();
            slice.map_async(MapMode::Read, move |v| {
                let _ = tx.send(v);
            });
            gpu.device.poll(PollType::wait_indefinitely())?;
            rx.recv()??;
            let bytes = slice.get_mapped_range()?;
            let start = u64::from_le_bytes(bytes[..8].try_into()?);
            let end = u64::from_le_bytes(bytes[8..].try_into()?);
            if i >= 20 && end > start {
                times.push(
                    (end.saturating_sub(start) as f64) * gpu.queue.get_timestamp_period() as f64
                        / 1e6,
                );
            }
            if i >= 20 && end > start {
                pass_time = times.last().copied();
            }
            drop(bytes);
            staging.unmap();
        }
        if csv {
            if i >= 20 {
                println!(
                    "{},{},{},{},{},{}",
                    i - 19,
                    encoded.as_nanos(),
                    (elapsed - encoded).as_nanos(),
                    pass_time.map(|time| time.to_string()).unwrap_or_default(),
                    canvas.instance_upload_bytes(),
                    canvas.batch_stats().reused
                );
            }
            continue;
        }
        if i == 19 || i == 139 {
            let c = gpu.device.get_internal_counters().hal;
            let bytes = |n: isize| {
                if n > 0 {
                    format!("{n} bytes")
                } else {
                    "bytes not reported".to_string()
                }
            };
            println!(
                "Frame {}: buffers {} ({}), textures {} ({}), retained boxes {}",
                i + 1,
                c.buffers.read(),
                bytes(c.buffer_memory.read()),
                c.textures.read(),
                bytes(c.texture_memory.read()),
                canvas.batch_stats().reused
            );
        }
    }
    if csv {
        return Ok(());
    }
    frames.sort_by(f64::total_cmp);
    println!(
        "Synchronized CPU + GPU frame p50 {:.4} ms, p95 {:.4} ms",
        frames[59], frames[113]
    );
    if !raw {
        return Ok(());
    }
    if times.len() != 120 {
        return Err(format!(
            "{} of 120 valid timestamp pairs. GPU percentiles unavailable on this backend",
            times.len()
        )
        .into());
    }
    times.sort_by(f64::total_cmp);
    println!(
        "{} GPU box pass p50 {:.4} ms, p95 {:.4} ms",
        adapter.get_info().name,
        times[59],
        times[113]
    );
    Ok(())
}
