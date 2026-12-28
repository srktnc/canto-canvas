//! Host-rendered depth-tested surfaces displayed by a Viewport3D element.
use super::{Canvas, Gpu, material};
use wgpu::*;

/// Owns color and depth attachments. Register before drawing UI. Resize
/// between frames and call release when removing it from a long-lived canvas.
pub struct Viewport3D {
    name: String,
    id: femtovg::ImageId,
    color: Texture,
    color_view: TextureView,
    depth: TextureView,
}
impl Viewport3D {
    pub const FORMAT: TextureFormat = TextureFormat::Rgba8Unorm;
    pub const DEPTH: TextureFormat = TextureFormat::Depth32Float;
    pub fn new(gpu: &Gpu, canvas: &mut Canvas, name: &str, size: [u32; 2]) -> Result<Self, String> {
        if canvas.image(name).is_some() {
            return Err(format!("image already registered: {name}"));
        }
        let result = Self::allocate(gpu, canvas, name, size)?;
        canvas.register_image(name, result.id);
        Ok(result)
    }
    fn allocate(
        gpu: &Gpu,
        canvas: &mut Canvas,
        name: &str,
        [width, height]: [u32; 2],
    ) -> Result<Self, String> {
        let (color, id) = material::create_viewport(gpu, canvas, name, width, height)?;
        let color_view = color.create_view(&Default::default());
        let depth = gpu
            .device
            .create_texture(&TextureDescriptor {
                label: Some("Canto viewport depth"),
                size: color.size(),
                mip_level_count: 1,
                sample_count: 1,
                dimension: TextureDimension::D2,
                format: Self::DEPTH,
                usage: TextureUsages::RENDER_ATTACHMENT,
                view_formats: &[],
                texture_binding_view_dimension: None,
            })
            .create_view(&Default::default());
        Ok(Self {
            name: name.to_owned(),
            id,
            color,
            color_view,
            depth,
        })
    }
    /// Returns true when external bind groups sampling the texture need rebuilding.
    pub fn resize(
        &mut self,
        gpu: &Gpu,
        canvas: &mut Canvas,
        size: [u32; 2],
    ) -> Result<bool, String> {
        if canvas.image(&self.name) != Some(self.id) {
            return Err("viewport registration changed".into());
        }
        if size == [self.color.width(), self.color.height()] {
            return Ok(false);
        }
        let next = Self::allocate(gpu, canvas, &self.name, size)?;
        canvas.detach_surface(&self.name, self.id)?;
        canvas.register_image(&self.name, next.id);
        *self = next;
        Ok(true)
    }
    /// Blocking RGBA8 readback for screenshots or tests, outside the frame loop.
    #[cfg(not(target_arch = "wasm32"))]
    pub fn read_rgba(&self, gpu: &Gpu) -> Result<Vec<u8>, Box<dyn std::error::Error>> {
        crate::snapshot::read_rgba(gpu, &self.color)
    }
    pub fn texture(&self) -> &Texture {
        &self.color
    }
    /// Record into a host encoder. Submit it before drawing the UI.
    pub fn pass<'a>(&self, encoder: &'a mut CommandEncoder, clear: Color) -> RenderPass<'a> {
        encoder.begin_render_pass(&RenderPassDescriptor {
            label: Some("Canto 3D viewport"),
            color_attachments: &[Some(RenderPassColorAttachment {
                view: &self.color_view,
                depth_slice: None,
                resolve_target: None,
                ops: Operations {
                    load: LoadOp::Clear(clear),
                    store: StoreOp::Store,
                },
            })],
            depth_stencil_attachment: Some(RenderPassDepthStencilAttachment {
                view: &self.depth,
                depth_ops: Some(Operations {
                    load: LoadOp::Clear(1.),
                    store: StoreOp::Discard,
                }),
                stencil_ops: None,
            }),
            ..Default::default()
        })
    }
    pub fn release(self, canvas: &mut Canvas) -> Result<(), String> {
        canvas.detach_surface(&self.name, self.id)
    }
}
