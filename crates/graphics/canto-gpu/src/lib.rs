//! Device creation and synchronous readback shared by native Canto renderers.
pub use canto_rhi::Gpu;
use std::error::Error;
use wgpu::*;

/// Read one single-sampled, four-byte color target with COPY_SRC usage.
/// The caller owns synchronization of writes before this call.
pub fn read_rgba(gpu: &Gpu, target: &Texture) -> Result<Vec<u8>, Box<dyn Error>> {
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
