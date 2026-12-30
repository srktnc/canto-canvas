use super::{Canvas, Gpu};
use femtovg::{ImageFlags, ImageInfo, PixelFormat};
/// Register a reusable RGBA8 color target for a native 3D renderer, a
/// procedural paint pass, or a stream of decoded RGBA frames.
pub fn viewport(
    gpu: &Gpu,
    canvas: &mut Canvas,
    name: &str,
    width: u32,
    height: u32,
) -> Result<wgpu::Texture, String> {
    if canvas.image(name).is_some() {
        return Err(format!("image already registered: {name}"));
    }
    let (target, id) = create_viewport(gpu, canvas, name, width, height)?;
    canvas.register_image(name, id);
    Ok(target)
}

#[doc(hidden)]
pub fn create_viewport(
    gpu: &Gpu,
    canvas: &mut Canvas,
    name: &str,
    width: u32,
    height: u32,
) -> Result<(wgpu::Texture, femtovg::ImageId), String> {
    let limit = gpu.device.limits().max_texture_dimension_2d;
    if width == 0
        || height == 0
        || width > limit
        || height > limit
        || u64::from(width) * u64::from(height) > 16_777_216
    {
        return Err("invalid shader image dimensions".into());
    }
    let target = gpu.device.create_texture(&wgpu::TextureDescriptor {
        label: Some(name),
        size: wgpu::Extent3d {
            width,
            height,
            depth_or_array_layers: 1,
        },
        mip_level_count: 1,
        sample_count: 1,
        dimension: wgpu::TextureDimension::D2,
        format: wgpu::TextureFormat::Rgba8Unorm,
        usage: wgpu::TextureUsages::RENDER_ATTACHMENT
            | wgpu::TextureUsages::TEXTURE_BINDING
            | wgpu::TextureUsages::COPY_DST
            | wgpu::TextureUsages::COPY_SRC,
        view_formats: &[],
        texture_binding_view_dimension: None,
    });
    let info = ImageInfo::new(
        ImageFlags::empty(),
        width as usize,
        height as usize,
        PixelFormat::Rgba8,
    );
    let id = canvas
        .vg
        .create_image_from_native_texture(target.clone(), info)
        .map_err(|e| e.to_string())?;
    Ok((target, id))
}
