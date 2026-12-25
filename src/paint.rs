use crate::window::Gpu;
pub use femtovg::{Align, Baseline, Color, Paint, Path};
use femtovg::{FontId, renderer::WGPURenderer};

#[derive(Clone, Copy, Default, Debug)]
pub struct Rect {
    pub x: f32,
    pub y: f32,
    pub w: f32,
    pub h: f32,
}
impl Rect {
    pub fn new(x: f32, y: f32, w: f32, h: f32) -> Self {
        Self { x, y, w, h }
    }
    pub fn center(self) -> (f32, f32) {
        (self.x + self.w * 0.5, self.y + self.h * 0.5)
    }
    pub fn inset(self, n: f32) -> Self {
        Self::new(self.x + n, self.y + n, self.w - 2. * n, self.h - 2. * n)
    }
}

pub struct Canvas {
    pub vg: femtovg::Canvas<WGPURenderer>,
    pub sans: FontId,
    pub serif: FontId,
    images: std::collections::HashMap<String, femtovg::ImageId>,
}
impl Canvas {
    pub fn new(gpu: &Gpu) -> Self {
        let mut vg =
            femtovg::Canvas::new(WGPURenderer::new(gpu.device.clone(), gpu.queue.clone())).unwrap();
        let sans = vg
            .add_font_mem(include_bytes!("../fonts/inter.ttf"))
            .unwrap();
        let serif = vg
            .add_font_mem(include_bytes!("../fonts/dmserifdisplay.ttf"))
            .unwrap();
        Self {
            vg,
            sans,
            serif,
            images: Default::default(),
        }
    }
    pub fn image(&self, name: &str) -> Option<femtovg::ImageId> {
        self.images.get(name).copied()
    }
    pub fn register_image(&mut self, name: &str, id: femtovg::ImageId) {
        self.images.insert(name.to_owned(), id);
    }
    pub fn frame(
        &mut self,
        gpu: &Gpu,
        target: &wgpu::Texture,
        scale: f32,
        draw: impl FnOnce(&mut Self, Rect),
    ) {
        let (w, h) = (target.width(), target.height());
        self.vg.set_size(w, h, scale);
        self.vg.clear_rect(0, 0, w, h, Color::black());
        self.vg.save();
        self.vg.scale(scale, scale);
        draw(self, Rect::new(0., 0., w as f32 / scale, h as f32 / scale));
        self.vg.restore();
        gpu.queue.submit(self.vg.flush_to_output(target));
    }
    pub fn rect(&mut self, r: Rect, radius: f32, paint: &Paint) {
        let mut path = Path::new();
        path.rounded_rect(r.x, r.y, r.w, r.h, radius);
        self.vg.fill_path(&path, paint);
    }
    pub fn dot(&mut self, x: f32, y: f32, r: f32, c: Color) {
        let mut p = Path::new();
        p.circle(x, y, r);
        self.vg.fill_path(&p, &Paint::color(c));
    }
    pub fn text(&mut self, r: Rect, s: &str, mut p: Paint, align: Align) {
        let (cx, cy) = r.center();
        let x = match align {
            Align::Left => r.x,
            Align::Right => r.x + r.w,
            Align::Center => cx,
        };
        p.set_text_align(align);
        p.set_text_baseline(Baseline::Middle);
        self.vg.fill_text(x, cy, s, &p).expect("text rendering");
    }
    pub fn font(&self, color: Color, size: f32, weight: f32, serif: bool) -> Paint {
        let mut p = Paint::color(color);
        p.set_font(&[if serif { self.serif } else { self.sans }]);
        p.set_font_size(size);
        p.set_font_weight(weight);
        p
    }
}
