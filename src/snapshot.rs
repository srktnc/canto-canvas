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
    let target = offscreen(&gpu, width, height)?;
    create(&gpu).render(&gpu, &target, scale);
    let pixels = read_rgba(&gpu, &target)?;
    let mut png = png::Encoder::new(sink()?, width, height);
    png.set_color(png::ColorType::Rgba);
    let mut writer = png.write_header()?;
    writer.write_image_data(&pixels)?;
    writer.finish()?;
    Ok(())
}

fn offscreen(gpu: &Gpu, width: u32, height: u32) -> Result<Texture, Box<dyn Error>> {
    if width.max(height) > gpu.device.limits().max_texture_dimension_2d {
        return Err("snapshot exceeds device dimensions".into());
    }
    let size = Extent3d {
        width,
        height,
        depth_or_array_layers: 1,
    };
    Ok(gpu.device.create_texture(&TextureDescriptor {
        label: Some("snapshot"),
        size,
        mip_level_count: 1,
        sample_count: 1,
        dimension: TextureDimension::D2,
        format: TextureFormat::Rgba8Unorm,
        usage: TextureUsages::RENDER_ATTACHMENT | TextureUsages::COPY_SRC,
        view_formats: &[],
        texture_binding_view_dimension: None,
    }))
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

/// A looping, fixed-rate animated PNG. The caller renders a complete
/// premultiplied RGBA frame at the supplied time on the same GPU each time.
#[derive(Clone, Copy, Debug)]
pub struct AnimationExport {
    pub width: u32,
    pub height: u32,
    pub frames: u32,
    pub fps: u16,
}

impl AnimationExport {
    fn validate(self, gpu: &Gpu) -> Result<(), Box<dyn Error>> {
        let limit = gpu.device.limits();
        if self.width == 0 || self.height == 0 || self.fps == 0 || self.frames == 0 {
            return Err("animation dimensions, frame count and frame rate must be positive".into());
        }
        let stride =
            (u64::from(self.width) * 4).next_multiple_of(u64::from(COPY_BYTES_PER_ROW_ALIGNMENT));
        if self.width.max(self.height) > limit.max_texture_dimension_2d
            || stride * u64::from(self.height) > limit.max_buffer_size
        {
            return Err("animation exceeds GPU limits".into());
        }
        Ok(())
    }

    /// Write a new file without overwriting an existing export. Remove an
    /// incomplete file if rendering or encoding fails.
    pub fn write_new(
        self,
        gpu: &Gpu,
        path: impl AsRef<Path>,
        render: impl FnMut(&Texture, std::time::Duration) -> Result<(), Box<dyn Error>>,
    ) -> Result<(), Box<dyn Error>> {
        self.validate(gpu)?;
        let path = path.as_ref();
        let file = File::create_new(path)?;
        let result = self.write_to(gpu, BufWriter::new(file), render);
        if result.is_err() {
            let _ = std::fs::remove_file(path);
        }
        result
    }

    /// Stream a complete APNG to a caller-owned sink. The frame clock
    /// samples [0, frames/fps) independently of actual rendering time.
    pub fn write_to(
        self,
        gpu: &Gpu,
        mut sink: impl std::io::Write,
        mut render: impl FnMut(&Texture, std::time::Duration) -> Result<(), Box<dyn Error>>,
    ) -> Result<(), Box<dyn Error>> {
        self.validate(gpu)?;
        let target = offscreen(gpu, self.width, self.height)?;
        let mut encoder = png::Encoder::new(&mut sink, self.width, self.height);
        encoder.set_color(png::ColorType::Rgba);
        encoder.set_compression(png::Compression::Fast);
        encoder.set_animated(self.frames, 0)?;
        encoder.set_frame_delay(1, self.fps)?;
        encoder.set_blend_op(png::BlendOp::Source)?;
        encoder.set_dispose_op(png::DisposeOp::None)?;
        encoder.validate_sequence(true);
        let mut writer = encoder.write_header()?;
        let mut previous = Vec::new();
        for frame in 0..self.frames {
            let time = std::time::Duration::from_secs_f64(f64::from(frame) / f64::from(self.fps));
            render(&target, time)?;
            let mut pixels = read_rgba(gpu, &target)?;
            for [r, g, b, a] in pixels.as_chunks_mut::<4>().0 {
                if *a == 255 {
                    continue;
                }
                let alpha = u32::from(*a);
                for value in [r, g, b] {
                    *value = if alpha == 0 {
                        0
                    } else {
                        ((u32::from(*value) * 255 + alpha / 2) / alpha).min(255) as u8
                    };
                }
            }
            let width = self.width as usize;
            let height = self.height as usize;
            if previous.is_empty() {
                writer.write_image_data(&pixels)?;
            } else {
                let (x, y, w, h) = changed_rect(&previous, &pixels, width);
                writer.reset_frame_position()?;
                writer.set_frame_dimension(w as u32, h as u32)?;
                writer.set_frame_position(x as u32, y as u32)?;
                if w == width && h == height {
                    writer.write_image_data(&pixels)?;
                } else {
                    // The old frame is no longer needed. Reuse it to pack
                    // changed scanlines without a third full-size allocation.
                    previous.clear();
                    for row in y..y + h {
                        let start = (row * width + x) * 4;
                        previous.extend_from_slice(&pixels[start..start + w * 4]);
                    }
                    writer.write_image_data(&previous)?;
                }
            }
            previous = pixels;
        }
        writer.finish()?;
        sink.flush()?;
        Ok(())
    }
}

// APNG requires a nonempty rectangle for every frame. An unchanged
// pixel preserves the exact delay even when consecutive frames match.
fn changed_rect(old: &[u8], new: &[u8], width: usize) -> (usize, usize, usize, usize) {
    let (mut left, mut right, mut top, mut bottom) = (width, 0, usize::MAX, 0);
    let stride = width * 4;
    for (y, (a, b)) in old
        .chunks_exact(stride)
        .zip(new.chunks_exact(stride))
        .enumerate()
    {
        if a == b {
            continue;
        }
        top = top.min(y);
        bottom = y + 1;
        if let Some(i) = a[..4 * left].iter().zip(b).position(|(x, y)| x != y) {
            left = i / 4;
        }
        if let Some(i) = a[right * 4..]
            .iter()
            .zip(&b[right * 4..])
            .rposition(|(x, y)| x != y)
        {
            right += i / 4 + 1;
        }
    }
    if bottom == 0 {
        (0, 0, 1, 1)
    } else {
        (left, top, right - left, bottom - top)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn frame_bounds_track_disjoint_pixels_and_repetitions() {
        let old = [0; 80];
        let mut next = old;
        assert_eq!(changed_rect(&old, &next, 5), (0, 0, 1, 1));
        next[4 * 8 + 3] = 1;
        assert_eq!(changed_rect(&old, &next, 5), (3, 1, 1, 1));
        next[4 * 11] = 1;
        assert_eq!(changed_rect(&old, &next, 5), (1, 1, 3, 2));
        next[0] = 1;
        next[79] = 1;
        assert_eq!(changed_rect(&old, &next, 5), (0, 0, 5, 4));
    }
    #[test]
    #[ignore = "requires a GPU"]
    fn failed_exports_leave_no_file_and_alpha_is_straight() {
        let (gpu, _) = Gpu::new(&Instance::default(), None);
        let dest = std::env::temp_dir().join(format!("canto-failed-{}.apng", std::process::id()));
        let export = AnimationExport {
            width: 17,
            height: 3,
            frames: 3,
            fps: 2,
        };
        for invalid in [
            AnimationExport { fps: 0, ..export },
            AnimationExport { width: 0, ..export },
            AnimationExport {
                frames: 0,
                ..export
            },
        ] {
            assert!(invalid.write_new(&gpu, &dest, |_, _| panic!()).is_err());
            assert!(!dest.exists());
        }
        let mut canvas = crate::paint::Canvas::new(&gpu);
        assert!(
            export
                .write_new(&gpu, &dest, |target, t| {
                    if !t.is_zero() {
                        return Err("intentional interruption".into());
                    }
                    canvas.frame(&gpu, target, 1., |_, _| {});
                    Ok(())
                })
                .is_err()
        );
        assert!(!dest.exists());
        let mut bytes = vec![];
        let mut samples = vec![];
        export
            .write_to(&gpu, &mut bytes, |target, t| {
                samples.push(t.as_millis());
                canvas.transparent_frame(&gpu, target, 1., |c, r| {
                    if t.is_zero() {
                        c.rect(
                            r,
                            0.,
                            &crate::paint::Paint::color(crate::paint::Color::rgba(255, 0, 0, 128)),
                        );
                    }
                });
                Ok(())
            })
            .unwrap();
        assert_eq!(samples, [0, 500, 1000]);
        use image::AnimationDecoder;
        let frames = image::codecs::png::PngDecoder::new(std::io::Cursor::new(bytes))
            .unwrap()
            .apng()
            .unwrap()
            .into_frames()
            .collect_frames()
            .unwrap();
        assert_eq!(frames[0].buffer().get_pixel(8, 1).0, [255, 0, 0, 128]);
        assert_eq!(frames[1].buffer().get_pixel(8, 1).0, [0, 0, 0, 0]);
        assert_eq!(frames[2].buffer(), frames[1].buffer());
    }
}
