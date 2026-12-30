//! GPU image ownership is opt-in. Raw registrations and producer-owned
//! render targets never enter this eviction queue.
use super::{Canvas, DecodedImage};
use std::{cell::Cell, collections::HashMap};
struct Entry {
    bytes: usize,
    used: Cell<u64>,
}
pub(crate) struct Residency {
    budget: usize,
    bytes: usize,
    tick: Cell<u64>,
    entries: HashMap<String, Entry>,
}
impl Default for Residency {
    fn default() -> Self {
        Self {
            budget: 64 * 1024 * 1024,
            bytes: 0,
            tick: Cell::new(0),
            entries: HashMap::new(),
        }
    }
}
impl Residency {
    pub(crate) fn touch(&self, name: &str) {
        if let Some(entry) = self.entries.get(name) {
            self.tick.set(self.tick.get().wrapping_add(1));
            entry.used.set(self.tick.get());
        }
    }
    pub(crate) fn forget(&mut self, name: &str) -> bool {
        if let Some(old) = self.entries.remove(name) {
            self.bytes -= old.bytes;
            true
        } else {
            false
        }
    }
}
impl Canvas {
    pub fn cached_image_bytes(&self) -> usize {
        self.residency.bytes
    }
    /// Set the RGBA pixel budget and immediately evict the least recently
    /// accessed private images. Call only between frames.
    pub fn set_image_budget(&mut self, bytes: usize) -> Result<(), String> {
        if self.frame.is_some() {
            return Err("change the image budget between frames".into());
        }
        self.residency.budget = bytes;
        self.evict()
    }
    fn evict(&mut self) -> Result<(), String> {
        while self.residency.bytes > self.residency.budget {
            let key = self
                .residency
                .entries
                .iter()
                .min_by_key(|(_, e)| e.used.get())
                .map(|(key, _)| key.clone())
                .ok_or("invalid image accounting")?;
            self.unload_image(&key)?;
        }
        Ok(())
    }
    /// Add an evictable named image. Resolve handles by name while drawing.
    /// A rejected replacement keeps the existing image.
    pub fn cache_image(&mut self, name: &str, image: &DecodedImage) -> Result<(), String> {
        if self.frame.is_some() {
            return Err("cache images between frames".into());
        }
        if image.bytes() > self.residency.budget {
            return Err("image exceeds GPU cache budget".into());
        }
        if self.images.contains_key(name) && !self.residency.entries.contains_key(name) {
            return Err("name belongs to a pinned image".into());
        }
        image.install(self, name)?;
        self.residency.forget(name);
        self.residency.entries.insert(
            name.to_owned(),
            Entry {
                bytes: image.bytes(),
                used: Cell::new(0),
            },
        );
        self.residency.bytes += image.bytes();
        self.residency.touch(name);
        self.evict()
    }
}
#[test]
#[ignore = "requires a GPU"]
fn lru_tracks_actual_reads_and_preserves_pinned_names() {
    use canto_gpu::Gpu;
    let (gpu, _) = Gpu::new(&wgpu::Instance::default(), None);
    let mut c = Canvas::new(&gpu);
    let small =
        DecodedImage::decode(br#"<svg xmlns="http://www.w3.org/2000/svg" width="4" height="4"/>"#)
            .unwrap();
    let large =
        DecodedImage::decode(br#"<svg xmlns="http://www.w3.org/2000/svg" width="8" height="8"/>"#)
            .unwrap();
    c.set_image_budget(128).unwrap();
    small.install(&mut c, "fixed").unwrap();
    assert!(c.cache_image("fixed", &small).is_err());
    c.cache_image("a", &small).unwrap();
    c.cache_image("b", &small).unwrap();
    let before = c.image("a");
    c.cache_image("c", &small).unwrap();
    assert!(c.image("b").is_none());
    assert!(c.cache_image("a", &large).is_err());
    assert_eq!(c.image("a"), before);
    assert_eq!(c.cached_image_bytes(), 128);
    c.set_image_budget(0).unwrap();
    assert_eq!(c.cached_image_bytes(), 0);
    assert!(c.image("fixed").is_some());
    assert!(c.image("a").is_none());
}
