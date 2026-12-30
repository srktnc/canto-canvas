//! Window-independent wgpu device and target requirements.
pub struct Gpu {
    pub device: wgpu::Device,
    pub queue: wgpu::Queue,
}

impl Gpu {
    pub fn new(
        instance: &wgpu::Instance,
        surface: Option<&wgpu::Surface<'_>>,
    ) -> (Self, wgpu::Adapter) {
        Self::try_new(instance, surface).expect("GPU initialization failed")
    }
    pub fn try_new(
        instance: &wgpu::Instance,
        surface: Option<&wgpu::Surface<'_>>,
    ) -> Result<(Self, wgpu::Adapter), String> {
        let adapter = pollster::block_on(instance.request_adapter(&wgpu::RequestAdapterOptions {
            compatible_surface: surface,
            ..Default::default()
        }))
        .map_err(|e| format!("GPU adapter: {e}"))?;
        let (device, queue) = pollster::block_on(adapter.request_device(&Default::default()))
            .map_err(|e| format!("GPU device: {e}"))?;
        Ok((Self { device, queue }, adapter))
    }
}

/// Test the format and shape shared by instanced passes and host overlays.
/// Callers still need RENDER_ATTACHMENT usage on the target.
#[inline]
pub fn supports_color_target(target: &wgpu::Texture) -> bool {
    matches!(
        target.format(),
        wgpu::TextureFormat::Rgba8Unorm
            | wgpu::TextureFormat::Bgra8Unorm
            | wgpu::TextureFormat::Rgba16Float
    ) && target.dimension() == wgpu::TextureDimension::D2
        && target.sample_count() == 1
        && target.mip_level_count() == 1
        && target.depth_or_array_layers() == 1
}
