//! Immediate and retained 2D painting with wgpu and FemtoVG.
pub mod assets;
mod display;
pub use canto_text::Glyph;
pub mod emoji;
mod surface;
mod viewport;
#[doc(hidden)]
pub use surface::Surface;
pub use viewport::{create_viewport, viewport};
pub const SANS_FONT: &[u8] = include_bytes!("../fonts/inter.ttf");
pub const SERIF_FONT: &[u8] = include_bytes!("../fonts/dmserifdisplay.ttf");
pub use display::DisplayList;
#[doc(hidden)]
pub use display::blit;
mod atlas;
pub use atlas::Atlas;
use canto_image::decode;
mod boxes;
#[doc(hidden)]
pub use boxes::SolidBox;
use canto_gpu::Gpu;
pub use femtovg::{Align, Baseline, Color, Paint, Path};
use femtovg::{FontId, renderer::WGPURenderer};

pub use canto_core::Rect;

/// The raw vector API remains available via dereferencing. A caller that
/// changes its state before Ui::draw may have established a custom clip,
/// layer or blend mode, so that UI pass must stay on the vector backend.
pub struct Vectors {
    raw: femtovg::Canvas<WGPURenderer>,
    touched: bool,
    clear: Option<(u32, u32)>,
}
impl std::ops::Deref for Vectors {
    type Target = femtovg::Canvas<WGPURenderer>;
    fn deref(&self) -> &Self::Target {
        &self.raw
    }
}
impl std::ops::DerefMut for Vectors {
    fn deref_mut(&mut self) -> &mut Self::Target {
        if let Some((w, h)) = self.clear.take() {
            self.raw.clear_rect(0, 0, w, h, Color::black());
        }
        self.touched = true;
        &mut self.raw
    }
}

struct Frame {
    target: wgpu::Texture,
    scale: f32,
    scissor: [u32; 4],
}

#[derive(Default, Debug, Clone, Copy)]
pub struct BatchStats {
    pub draws: usize,
    pub reused: usize,
    pub instances: usize,
    pub uploaded_instances: usize,
}

pub struct Canvas {
    pub vg: Vectors,
    frame: Option<Frame>,
    size: Option<(u32, u32, u32)>,
    device: wgpu::Device,
    queue: wgpu::Queue,
    boxes: boxes::Boxes,
    last_fill: Option<(u64, u32, u32, u32, wgpu::TextureFormat)>,
    stats: BatchStats,
    upload_bytes: u64,
    box_submissions: usize,
    replays: Vec<wgpu::RenderBundle>,
    replay_clear: bool,
    batch_enabled: bool,
    pub sans: FontId,
    builtin_sans: FontId,
    builtin_serif: FontId,
    identity: std::sync::Arc<()>,
    surface_canvas: Option<Box<Canvas>>,
    surfaces: Vec<(std::sync::Weak<()>, femtovg::ImageId)>,
    pub serif: FontId,
    pub(crate) emoji: emoji::Cache,
    fonts: std::collections::HashMap<u64, FontId>,
    residency: assets::Residency,
    images: std::collections::HashMap<String, femtovg::ImageId>,
}
impl Canvas {
    /// Cache a font registered by a text context with a unique face key.
    #[doc(hidden)]
    pub fn cached_font(&mut self, key: u64, bytes: &[u8]) -> Option<FontId> {
        if let Some(id) = self.fonts.get(&key) {
            return Some(*id);
        }
        let id = self.vg.add_font_mem(bytes).ok()?;
        self.fonts.insert(key, id);
        Some(id)
    }

    pub fn new(gpu: &Gpu) -> Self {
        Self::from_wgpu(&gpu.device, &gpu.queue)
    }
    /// Share an existing device and its queue. The host owns presentation.
    pub fn from_wgpu(device: &wgpu::Device, queue: &wgpu::Queue) -> Self {
        let mut vg =
            femtovg::Canvas::new(WGPURenderer::new(device.clone(), queue.clone())).unwrap();
        let sans = vg.add_font_mem(SANS_FONT).unwrap();
        let serif = vg.add_font_mem(SERIF_FONT).unwrap();
        Self {
            vg: Vectors {
                raw: vg,
                touched: false,
                clear: None,
            },
            frame: None,
            size: None,
            device: device.clone(),
            queue: queue.clone(),
            boxes: Default::default(),
            last_fill: None,
            stats: Default::default(),
            upload_bytes: 0,
            box_submissions: 0,
            replays: Vec::new(),
            replay_clear: false,
            batch_enabled: true,
            sans,
            builtin_sans: sans,
            builtin_serif: serif,
            identity: Default::default(),
            surface_canvas: None,
            surfaces: Vec::new(),
            serif,
            residency: Default::default(),
            images: Default::default(),
            emoji: Default::default(),
            fonts: Default::default(),
        }
    }
    #[doc(hidden)]
    pub fn surface_scale(&self) -> Option<f32> {
        let scale = self.frame.as_ref()?.scale;
        (self.sans == self.builtin_sans
            && self.serif == self.builtin_serif
            && self.fonts.is_empty()
            && self.vg.transform().0 == [scale, 0., 0., scale, 0., 0.])
        .then_some(scale)
    }
    pub fn image(&self, name: &str) -> Option<femtovg::ImageId> {
        self.residency.touch(name);
        self.images.get(name).copied()
    }
    #[doc(hidden)]
    pub fn detach_surface(&mut self, name: &str, id: femtovg::ImageId) -> Result<(), String> {
        if self.images.get(name) != Some(&id) {
            return Err("viewport registration changed".into());
        }
        self.images.remove(name);
        if !self.images.values().any(|stored| *stored == id) {
            self.vg.delete_image(id);
        }
        Ok(())
    }
    pub fn register_image(&mut self, name: &str, id: femtovg::ImageId) {
        let managed = self.residency.forget(name);
        if let Some(old) = self.images.insert(name.to_owned(), id)
            && managed
            && old != id
            && !self.images.values().any(|v| *v == old)
        {
            self.vg.delete_image(old);
        }
    }
    /// Register a PNG, JPEG, GIF, WebP or SVG by name. Stylesheets do not open files.
    pub fn load_image(&mut self, name: &str, data: &[u8]) -> Result<(), String> {
        let pixels = decode(data)?;
        let handle = self.upload(&pixels)?;
        self.register_image(name, handle);
        Ok(())
    }
    fn upload(&mut self, pixels: &resvg::tiny_skia::Pixmap) -> Result<femtovg::ImageId, String> {
        if pixels.width().max(pixels.height()) > self.device.limits().max_texture_dimension_2d {
            return Err("image exceeds GPU texture dimensions".into());
        }
        let raw: &[rgb::RGBA8] = rgb::FromSlice::as_rgba(pixels.data());
        let handle = self
            .vg
            .create_image(
                imgref::ImgRef::new(raw, pixels.width() as usize, pixels.height() as usize),
                femtovg::ImageFlags::PREMULTIPLIED,
            )
            .map_err(|e| e.to_string())?;
        Ok(handle)
    }
    pub fn frame(
        &mut self,
        _gpu: &Gpu,
        target: &wgpu::Texture,
        scale: f32,
        draw: impl FnOnce(&mut Self, Rect),
    ) {
        self.render_region(
            target,
            scale,
            [0, 0, target.width(), target.height()],
            Some(Color::black()),
            draw,
        )
    }
    /// Draw over an initialized host texture on this canvas's device.
    /// Submit scene commands first. This submits the overlay without presenting.
    pub fn overlay(
        &mut self,
        target: &wgpu::Texture,
        scale: f32,
        draw: impl FnOnce(&mut Self, Rect),
    ) -> Result<(), String> {
        if !scale.is_finite()
            || scale <= 0.
            || !(target.width().max(target.height()) as f32 / scale).is_finite()
        {
            return Err("invalid overlay scale".into());
        }
        if !target
            .usage()
            .contains(wgpu::TextureUsages::RENDER_ATTACHMENT)
            || !matches!(
                target.format(),
                wgpu::TextureFormat::Rgba8Unorm
                    | wgpu::TextureFormat::Bgra8Unorm
                    | wgpu::TextureFormat::Rgba16Float
            )
            || target.dimension() != wgpu::TextureDimension::D2
            || target.sample_count() != 1
            || target.mip_level_count() != 1
            || target.depth_or_array_layers() != 1
        {
            return Err("expected a single-layer, single-sample RGBA8/BGRA8 Unorm or RGBA16Float 2D render attachment with one mip".into());
        }
        self.render_region(
            target,
            scale,
            [0, 0, target.width(), target.height()],
            None,
            draw,
        );
        Ok(())
    }
    /// Clear to transparent black for a window with `with_transparent(true)`.
    /// Apply alpha to the background fill to keep controls opaque.
    pub fn transparent_frame(
        &mut self,
        _gpu: &Gpu,
        target: &wgpu::Texture,
        scale: f32,
        draw: impl FnOnce(&mut Self, Rect),
    ) {
        self.render_region(
            target,
            scale,
            [0, 0, target.width(), target.height()],
            Some(Color::rgba(0, 0, 0, 0)),
            draw,
        )
    }
    /// Redraw a logical damage rectangle on a persistent, already initialized
    /// texture. Include both old and new bounds and any effect margins.
    /// For a new swapchain image or a resized target use a full frame.
    pub fn frame_region(
        &mut self,
        _gpu: &Gpu,
        target: &wgpu::Texture,
        scale: f32,
        damage: Rect,
        draw: impl FnOnce(&mut Self, Rect),
    ) {
        let x = (damage.x * scale).floor() as u32;
        let y = (damage.y * scale).floor() as u32;
        let right = (((damage.x + damage.w) * scale).ceil() as u32).min(target.width());
        let bottom = (((damage.y + damage.h) * scale).ceil() as u32).min(target.height());
        if damage.w <= 0. || damage.h <= 0. || right <= x || bottom <= y {
            self.stats = BatchStats::default();
            self.upload_bytes = 0;
            self.box_submissions = 0;
            return;
        }
        self.render_region(
            target,
            scale,
            [x, y, right - x, bottom - y],
            Some(Color::black()),
            draw,
        )
    }
    #[doc(hidden)]
    pub fn render_region(
        &mut self,
        target: &wgpu::Texture,
        scale: f32,
        scissor: [u32; 4],
        clear: Option<Color>,
        draw: impl FnOnce(&mut Self, Rect),
    ) {
        let (w, h) = (target.width(), target.height());
        let [x, y, width, height] = scissor;
        self.surfaces.retain(|(owner, image)| {
            if owner.strong_count() == 0 {
                self.vg.delete_image(*image);
                false
            } else {
                true
            }
        });
        if self.surfaces.is_empty() {
            self.surface_canvas = None;
        }
        self.emoji.trim(&mut self.vg);
        let size = (w, h, scale.to_bits());
        if self.size != Some(size) {
            self.vg.set_size(w, h, scale);
            self.size = Some(size);
        }
        let defer_black = scissor == [0, 0, w, h] && clear == Some(Color::black());
        if !defer_black && let Some(clear) = clear {
            self.vg.clear_rect(x, y, width, height, clear);
        }
        self.vg.save();
        if scissor != [0, 0, w, h] {
            self.vg
                .scissor(x as f32, y as f32, width as f32, height as f32);
        }
        self.vg.scale(scale, scale);
        self.stats = BatchStats::default();
        self.upload_bytes = 0;
        self.box_submissions = 0;
        // Give the first real render pass ownership of the clear. This skips
        // an empty vector pass in scenes drawn entirely by instancing.
        self.vg.clear = defer_black.then_some((w, h));
        self.vg.touched = false;
        self.frame = Some(Frame {
            target: target.clone(),
            scale,
            scissor,
        });
        draw(self, Rect::new(0., 0., w as f32 / scale, h as f32 / scale));
        self.finish_replays();
        self.frame = None;
        self.vg.restore();
        if let Some(commands) = self.vg.flush_to_output(target) {
            self.queue.submit([commands]);
        }
    }
    /// Disable to compare against the original vector rasterizer.
    pub fn set_batching(&mut self, enabled: bool) {
        self.batch_enabled = enabled;
    }
    /// Timestamp the next batched box pass. Supply a timestamp query set
    /// with two entries and a 16-byte QUERY_RESOLVE buffer on this device.
    #[cfg(feature = "profiling")]
    pub fn timestamp_next_batch(&mut self, queries: &wgpu::QuerySet, resolve: &wgpu::Buffer) {
        self.boxes.timestamps = Some((queries.clone(), resolve.clone()));
    }
    /// Limit additional retained instance buffers. The active draw buffer is always available.
    pub fn set_batch_cache_budget(&mut self, bytes: u64) {
        self.boxes.set_budget(bytes);
    }
    /// Allocated bytes for active and cached GPU instance buffers, excluding uniforms.
    pub fn instance_buffer_bytes(&self) -> u64 {
        self.boxes.resident_bytes()
    }
    /// CPU heap capacity of the box renderer's staging and comparison arrays.
    pub fn host_instance_bytes(&self) -> u64 {
        self.boxes.host_instance_bytes()
    }
    /// Instance data transferred this frame, excluding uniforms and vector passes.
    pub fn instance_upload_bytes(&self) -> u64 {
        self.upload_bytes
    }
    /// Queue submissions containing box draws during the last frame.
    pub fn box_submissions(&self) -> usize {
        self.box_submissions
    }
    pub fn batch_stats(&self) -> BatchStats {
        self.stats
    }
    #[doc(hidden)]
    pub fn can_batch(&self) -> bool {
        self.batch_enabled
            && !self.vg.touched
            && self.frame.as_ref().is_some_and(|f| {
                matches!(
                    f.target.format(),
                    wgpu::TextureFormat::Rgba8Unorm
                        | wgpu::TextureFormat::Bgra8Unorm
                        | wgpu::TextureFormat::Rgba16Float
                ) && f.target.sample_count() == 1
                    && f.target.mip_level_count() == 1
                    && f.target.depth_or_array_layers() == 1
            })
    }
    #[doc(hidden)]
    pub fn push_box(&mut self, shape: SolidBox, m: femtovg::Transform2D) -> bool {
        let f = self.frame.as_ref().unwrap();
        if let Some(instance) = shape.transformed(m, f.scale, &f.target) {
            self.boxes.push(instance);
            true
        } else {
            false
        }
    }
    #[doc(hidden)]
    pub fn submit_boxes(&mut self) -> bool {
        // A short run is cheaper to draw in the current vector pass.
        if self.boxes.len() < 16 {
            self.boxes.clear();
            return false;
        }
        self.last_fill = None;
        self.boxes.select(None);
        self.flush_group(self.boxes.len(), [0., 0.], false);
        true
    }
    #[doc(hidden)]
    pub fn patch_box(&mut self, slot: usize, shape: SolidBox, m: femtovg::Transform2D) -> bool {
        let f = self.frame.as_ref().unwrap();
        let Some(instance) = shape.transformed(m, f.scale, &f.target) else {
            return false;
        };
        self.boxes.patch(slot, instance);
        true
    }
    #[doc(hidden)]
    pub fn retained_group(
        &mut self,
        key: (u64, usize),
        count: usize,
        position: [f32; 2],
        build: impl FnOnce(&mut Self, bool) -> bool,
    ) -> bool {
        let f = self.frame.as_ref().unwrap();
        let w = f.target.width();
        let h = f.target.height();
        let id = (key.0, key.1, w, h, f.scale.to_bits(), f.target.format());
        let offset = [
            2. * position[0] * f.scale / w as f32,
            -2. * position[1] * f.scale / h as f32,
        ];
        self.last_fill = None;
        let reused = self.boxes.select(Some(id));
        if !build(self, reused) {
            self.boxes.abandon();
            return false;
        }
        self.flush_group(count, offset, reused);
        true
    }
    // A single UI traversal visits each retained key once. Submit before
    // arbitrary callbacks, transient runs or misses that may reuse storage.
    #[doc(hidden)]
    pub fn finish_replays(&mut self) {
        if self.replays.is_empty() {
            return;
        }
        let f = self.frame.as_ref().unwrap();
        let commands = self.boxes.encode_replays(
            &self.device,
            &f.target,
            f.scissor,
            self.replay_clear,
            &self.replays,
        );
        // Region and transparent frames may have a vector clear queued
        // before the first box. It must precede the shared pass.
        let vectors = self.vg.raw.flush_to_output(&f.target);
        self.queue.submit(vectors.into_iter().chain([commands]));
        self.box_submissions += 1;
        self.replays.clear();
    }

    fn flush_group(&mut self, count: usize, offset: [f32; 2], reused: bool) {
        if reused && !self.vg.touched {
            if self.replays.is_empty() {
                self.replay_clear = self.vg.clear.take().is_some();
            }
            let f = self.frame.as_ref().unwrap();
            let (uploaded, bundle) =
                self.boxes
                    .replay(&self.device, &self.queue, &f.target, offset);
            self.replays.push(bundle);
            self.stats.reused += count - uploaded;
            self.stats.instances += count;
            self.stats.draws += 1;
            self.stats.uploaded_instances += uploaded;
            self.upload_bytes += self.boxes.last_upload_bytes();
            return;
        }
        self.draw_group(count, offset, reused);
    }
    fn draw_group(&mut self, count: usize, offset: [f32; 2], reused: bool) {
        self.finish_replays();
        let target = &self.frame.as_ref().unwrap().target;
        self.stats.instances += count;
        self.stats.draws += 1;
        let clear = self.vg.clear.take().is_some();
        let vectors = self.vg.flush_to_output(target);
        let (uploaded, boxes) = self.boxes.draw(
            &self.device,
            &self.queue,
            target,
            self.frame.as_ref().unwrap().scissor,
            offset,
            (reused, clear),
        );
        if reused {
            self.stats.reused += count - uploaded;
        }
        self.stats.uploaded_instances += uploaded;
        self.upload_bytes += self.boxes.last_upload_bytes();
        // Preserve paint order across the preceding vector pass.
        self.queue.submit(vectors.into_iter().chain([boxes]));
        self.box_submissions += 1;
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
