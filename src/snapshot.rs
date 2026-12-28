//! Render the same scene offscreen without opening a window.
use crate::window::{Gpu, Scene};
use std::{error::Error, fs::File, io::BufWriter, path::Path};
use wgpu::*;

pub fn snapshot<S: Scene>(
    file: impl AsRef<Path>,
    width: u32,
    height: u32,
    scale: f32,
    create: impl FnOnce(&Gpu) -> S,
) -> Result<(), Box<dyn Error>> {
    encode_snapshot(
        || Ok(BufWriter::new(File::create(file)?)),
        width,
        height,
        scale,
        create,
    )
}
/// Encode a PNG to a caller-owned sink without a temporary file.
pub fn snapshot_to<S: Scene>(
    sink: impl std::io::Write,
    width: u32,
    height: u32,
    scale: f32,
    create: impl FnOnce(&Gpu) -> S,
) -> Result<(), Box<dyn Error>> {
    encode_snapshot(|| Ok(sink), width, height, scale, create)
}
fn encode_snapshot<S: Scene, W: std::io::Write>(
    sink: impl FnOnce() -> std::io::Result<W>,
    width: u32,
    height: u32,
    scale: f32,
    create: impl FnOnce(&Gpu) -> S,
) -> Result<(), Box<dyn Error>> {
    if width == 0 || height == 0 || !scale.is_finite() || scale <= 0. {
        return Err("invalid snapshot dimensions or scale".into());
    }
    let (gpu, _) = Gpu::try_new(&Instance::default(), None)?;
    if width.max(height) > gpu.device.limits().max_texture_dimension_2d {
        return Err("snapshot exceeds device dimensions".into());
    }
    let size = Extent3d {
        width,
        height,
        depth_or_array_layers: 1,
    };
    let target = gpu.device.create_texture(&TextureDescriptor {
        label: Some("snapshot"),
        size,
        mip_level_count: 1,
        sample_count: 1,
        dimension: TextureDimension::D2,
        format: TextureFormat::Rgba8Unorm,
        usage: TextureUsages::RENDER_ATTACHMENT | TextureUsages::COPY_SRC,
        view_formats: &[],
        texture_binding_view_dimension: None,
    });
    create(&gpu).render(&gpu, &target, scale);
    let pixels = read_rgba(&gpu, &target)?;
    let mut png = png::Encoder::new(sink()?, width, height);
    png.set_color(png::ColorType::Rgba);
    let mut writer = png.write_header()?;
    writer.write_image_data(&pixels)?;
    writer.finish()?;
    Ok(())
}

pub(crate) fn read_rgba(gpu: &Gpu, target: &Texture) -> Result<Vec<u8>, Box<dyn Error>> {
    let size = target.size();
    let (width, height) = (size.width, size.height);
    let row = width * 4;
    let stride = row.next_multiple_of(COPY_BYTES_PER_ROW_ALIGNMENT);
    let buffer = gpu.device.create_buffer(&BufferDescriptor {
        label: Some("readback"),
        size: u64::from(stride) * u64::from(height),
        usage: BufferUsages::MAP_READ | BufferUsages::COPY_DST,
        mapped_at_creation: false,
    });
    let mut encoder = gpu.device.create_command_encoder(&Default::default());
    encoder.copy_texture_to_buffer(
        target.as_image_copy(),
        TexelCopyBufferInfo {
            buffer: &buffer,
            layout: TexelCopyBufferLayout {
                offset: 0,
                bytes_per_row: Some(stride),
                rows_per_image: Some(height),
            },
        },
        size,
    );
    gpu.queue.submit([encoder.finish()]);
    let slice = buffer.slice(..);
    let (tx, rx) = std::sync::mpsc::channel();
    slice.map_async(MapMode::Read, move |result| {
        let _ = tx.send(result);
    });
    gpu.device.poll(PollType::wait_indefinitely())?;
    rx.recv()??;
    let bytes = slice.get_mapped_range()?;
    let pixels: Vec<u8> = bytes
        .chunks_exact(stride as usize)
        .flat_map(|r| r[..row as usize].iter().copied())
        .collect();
    Ok(pixels)
}
