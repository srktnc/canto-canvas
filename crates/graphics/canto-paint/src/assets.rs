//! GPU registration and texture residency.
use super::Canvas;
mod residency;
#[cfg(not(target_arch = "wasm32"))]
pub use canto_image::ImageLoader;
pub use canto_image::{DecodedImage, ImageCache, ImageFrames, JpegPreview};
pub(super) use residency::Residency;

impl canto_image::ImageTarget for Canvas {
    fn install_pixels(&mut self, image: &DecodedImage, name: &str) -> Result<(), String> {
        let c = self;
        if c.frame.is_some() {
            return Err("install images between frames".into());
        }
        if let Some(old) = c.image(name) {
            let (w, h) = c.vg.image_size(old).map_err(|e| e.to_string())?;
            if [w as u32, h as u32] == image.size() {
                let rgba: &[rgb::RGBA8] = rgb::FromSlice::as_rgba(image.pixmap().data());
                return c
                    .vg
                    .update_image(old, imgref::ImgRef::new(rgba, w, h), 0, 0)
                    .map_err(|e| e.to_string());
            }
        }
        let image = c.upload(image.pixmap())?;
        c.unload_image(name)?;
        c.register_image(name, image);
        Ok(())
    }
}
impl Canvas {
    pub fn unload_image(&mut self, name: &str) -> Result<bool, String> {
        if self.frame.is_some() {
            return Err("unload images between frames".into());
        }
        self.residency.forget(name);
        let Some(id) = self.images.remove(name) else {
            return Ok(false);
        };
        if !self.images.values().any(|&v| v == id) {
            self.vg.delete_image(id)
        }
        Ok(true)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    #[ignore = "requires a GPU"]
    fn same_size_updates_reuse_the_texture() {
        let (gpu, _) = canto_gpu::Gpu::new(&wgpu::Instance::default(), None);
        let mut c = Canvas::new(&gpu);
        let image = DecodedImage::decode(
            br#"<svg xmlns="http://www.w3.org/2000/svg" width="3" height="2"/>"#,
        )
        .unwrap();
        image.install(&mut c, "x").unwrap();
        let id = c.image("x").unwrap();
        image.install(&mut c, "x").unwrap();
        assert_eq!(c.image("x").unwrap(), id);
        assert!(c.unload_image("x").unwrap());
        assert!(c.image("x").is_none());
    }
}
