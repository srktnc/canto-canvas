//! Resolve clicks against the last rendered fragment, including alpha cutouts.
//! No per-frame readback. Only scenes with MASK or BLEND allocate this target.
use glam::Vec2;
use wgpu::*;

pub(super) struct Coverage {
    device: Device,
    queue: Queue,
    texture: Option<Texture>,
    readback: Buffer,
}
impl Coverage {
    pub fn new(d: &Device, q: &Queue) -> Self {
        let readback = d.create_buffer(&BufferDescriptor {
            label: Some("face id"),
            size: 4,
            usage: BufferUsages::COPY_DST | BufferUsages::MAP_READ,
            mapped_at_creation: false,
        });
        Self {
            device: d.clone(),
            queue: q.clone(),
            texture: None,
            readback,
        }
    }
    pub fn view(&mut self, size: Extent3d) -> TextureView {
        if self.texture.as_ref().is_none_or(|t| t.size() != size) {
            self.texture = Some(self.device.create_texture(&TextureDescriptor {
                label: Some("visible triangle IDs"),
                size,
                mip_level_count: 1,
                sample_count: 1,
                dimension: TextureDimension::D2,
                format: TextureFormat::R32Uint,
                usage: TextureUsages::RENDER_ATTACHMENT | TextureUsages::COPY_SRC,
                texture_binding_view_dimension: None,
                view_formats: &[],
            }));
        }
        self.texture
            .as_ref()
            .unwrap()
            .create_view(&Default::default())
    }
    pub fn face(&self, uv: Vec2) -> Option<usize> {
        let t = self.texture.as_ref()?;
        if !(0.0..1.).contains(&uv.x) || !(0.0..1.).contains(&uv.y) {
            return None;
        }
        let origin = Origin3d {
            x: ((uv.x * t.width() as f32) as u32).min(t.width() - 1),
            y: ((uv.y * t.height() as f32) as u32).min(t.height() - 1),
            z: 0,
        };
        let mut encoder = self.device.create_command_encoder(&Default::default());
        encoder.copy_texture_to_buffer(
            TexelCopyTextureInfo {
                origin,
                ..t.as_image_copy()
            },
            TexelCopyBufferInfo {
                buffer: &self.readback,
                layout: Default::default(),
            },
            Extent3d {
                width: 1,
                height: 1,
                depth_or_array_layers: 1,
            },
        );
        self.queue.submit([encoder.finish()]);
        let slice = self.readback.slice(..);
        let (tx, rx) = std::sync::mpsc::channel();
        slice.map_async(MapMode::Read, move |result| {
            let _ = tx.send(result);
        });
        self.device.poll(PollType::wait_indefinitely()).ok()?;
        rx.recv().ok()?.ok()?;
        let id = slice
            .get_mapped_range()
            .ok()
            .map(|bytes| u32::from_ne_bytes(bytes[..4].try_into().unwrap()));
        self.readback.unmap();
        id?.checked_sub(1).map(|v| v as usize)
    }
}
