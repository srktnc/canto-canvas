//! Persistent viewport owned by a widget, with a separate vector context for
//! partial updates. Image registrations belong to the presenting canvas.
use super::{Canvas, Gpu, Rect, create_viewport};
use std::sync::{Arc, Weak};

pub struct Surface {
    owner: Weak<()>,
    _live: Arc<()>,
    image: femtovg::ImageId,
    texture: wgpu::Texture,
    canvas: Box<Canvas>,
    scale: f32,
}

impl Surface {
    pub fn new(
        parent: &mut Canvas,
        size: [u32; 2],
        scale: f32,
        previous: Option<Self>,
    ) -> Option<Self> {
        let gpu = Gpu {
            device: parent.device.clone(),
            queue: parent.queue.clone(),
        };
        let (texture, image) =
            create_viewport(&gpu, parent, "editor rows", size[0], size[1]).ok()?;
        let live = Arc::new(());
        parent.surfaces.push((Arc::downgrade(&live), image));
        Some(Self {
            owner: Arc::downgrade(&parent.identity),
            _live: live,
            image,
            texture,
            canvas: previous
                .filter(|old| old.owner.ptr_eq(&Arc::downgrade(&parent.identity)))
                .map(|old| old.canvas)
                .unwrap_or_else(|| Box::new(Canvas::new(&gpu))),
            scale,
        })
    }
    pub fn matches(&self, parent: &Canvas, size: [u32; 2], scale: f32) -> bool {
        self.owner.ptr_eq(&Arc::downgrade(&parent.identity))
            && self.scale == scale
            && [self.texture.width(), self.texture.height()] == size
    }
    pub fn update(&mut self, draw: impl FnOnce(&mut Canvas)) {
        let t = &self.texture;
        self.canvas.render_region(
            t,
            self.scale,
            [0, 0, t.width(), t.height()],
            None,
            |canvas, _| draw(canvas),
        );
    }
    pub fn present(&self, parent: &mut Canvas, r: Rect, area: Rect) {
        parent.rect(
            area,
            0.,
            &super::Paint::image(self.image, r.x, r.y, r.w, r.h, 0., 1.),
        );
    }
}
