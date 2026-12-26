//! Bounded raster decoding, animated frames and a device-independent LRU.
use super::Canvas;
use image::{AnimationDecoder, ImageDecoder, ImageFormat, ImageReader, Limits};
use resvg::tiny_skia::{IntSize, Pixmap};
use std::{collections::VecDeque, io::Cursor, time::Duration};

mod residency;
mod stream;
pub(super) use residency::Residency;
pub use stream::JpegPreview;
const MAX_BYTES: usize = 64 * 1024 * 1024;
fn limits() -> Limits {
    let mut l = Limits::default();
    l.max_image_width = Some(16384);
    l.max_image_height = Some(16384);
    l.max_alloc = Some(128 * 1024 * 1024);
    l
}
fn dimensions((w, h): (u32, u32)) -> Result<(), String> {
    if w.min(h) == 0 || w.max(h) > 16384 || u64::from(w) * u64::from(h) > 16_777_216 {
        return Err("image exceeds pixel budget".into());
    }
    Ok(())
}
fn premultiply(image: image::RgbaImage) -> Result<Pixmap, String> {
    let size = IntSize::from_wh(image.width(), image.height()).ok_or("invalid size")?;
    let mut bytes = image.into_raw();
    for [r, g, b, a] in bytes.as_chunks_mut::<4>().0 {
        for c in [r, g, b] {
            *c = ((u16::from(*c) * u16::from(*a) + 127) / 255) as u8
        }
    }
    Pixmap::from_vec(bytes, size).ok_or("invalid RGBA image".into())
}
pub(super) fn raster(data: &[u8], format: ImageFormat) -> Result<Pixmap, String> {
    let mut reader = ImageReader::with_format(Cursor::new(data), format);
    reader.limits(limits());
    let decoder = reader.into_decoder().map_err(|e| e.to_string())?;
    dimensions(decoder.dimensions())?;
    let pixels = image::DynamicImage::from_decoder(decoder).map_err(|e| e.to_string())?;
    premultiply(pixels.into_rgba8())
}

/// Pixels can be prepared on a worker and uploaded on the rendering thread.
pub struct DecodedImage(pub(super) Pixmap);
impl DecodedImage {
    pub fn decode(bytes: &[u8]) -> Result<Self, String> {
        super::decode(bytes).map(Self)
    }
    pub fn size(&self) -> [u32; 2] {
        [self.0.width(), self.0.height()]
    }
    pub fn bytes(&self) -> usize {
        self.0.data().len()
    }
    /// Install or replace a privately owned image between frames. Do not use
    /// this API for names owned by a texture producer such as a shader.
    pub fn install(&self, c: &mut Canvas, name: &str) -> Result<(), String> {
        if c.frame.is_some() {
            return Err("install images between frames".into());
        }
        if let Some(old) = c.image(name) {
            let (w, h) = c.vg.image_size(old).map_err(|e| e.to_string())?;
            if [w as u32, h as u32] == self.size() {
                let rgba: &[rgb::RGBA8] = rgb::FromSlice::as_rgba(self.0.data());
                return c
                    .vg
                    .update_image(old, imgref::ImgRef::new(rgba, w, h), 0, 0)
                    .map_err(|e| e.to_string());
            }
        }
        let image = c.upload(&self.0)?;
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

/// Decoded CPU pixels only. GPU registrations remain live until explicitly released.
pub struct ImageCache {
    entries: VecDeque<(String, DecodedImage)>,
    budget: usize,
    used: usize,
}
impl ImageCache {
    pub fn new(bytes: usize) -> Self {
        Self {
            entries: VecDeque::new(),
            budget: bytes,
            used: 0,
        }
    }
    pub fn resident_bytes(&self) -> usize {
        self.used
    }
    pub fn get(&mut self, key: &str) -> Option<&DecodedImage> {
        let i = self.entries.iter().position(|(k, _)| k == key)?;
        let pair = self.entries.remove(i)?;
        self.entries.push_back(pair);
        self.entries.back().map(|(_, image)| image)
    }
    pub fn insert(&mut self, key: String, image: DecodedImage) -> Result<(), String> {
        if image.bytes() > self.budget {
            return Err("image exceeds cache budget".into());
        }
        if let Some(i) = self.entries.iter().position(|(k, _)| k == &key) {
            self.used -= self.entries.remove(i).unwrap().1.bytes();
        }
        while image.bytes() > self.budget - self.used {
            self.used -= self.entries.pop_front().unwrap().1.bytes();
        }
        self.used += image.bytes();
        self.entries.push_back((key, image));
        Ok(())
    }
}

/// Decode one composited frame at a time in presentation order. The caller
/// decides whether to replay and how to handle zero-delay frames.
pub struct ImageFrames<'a>(image::Frames<'a>);
impl<'a> ImageFrames<'a> {
    pub fn new(data: &'a [u8]) -> Result<Self, String> {
        use image::codecs::{gif::GifDecoder, png::PngDecoder, webp::WebPDecoder};
        if data.len() > MAX_BYTES {
            return Err("encoded image exceeds budget".into());
        }
        let source = Cursor::new(data);
        let err = |e: image::ImageError| e.to_string();
        let frames = match image::guess_format(data).map_err(err)? {
            ImageFormat::Png => {
                let decoder = PngDecoder::with_limits(source, limits()).map_err(err)?;
                dimensions(decoder.dimensions())?;
                if !decoder.is_apng().map_err(err)? {
                    return Err("expected an animated PNG".into());
                }
                decoder.apng().map_err(err)?.into_frames()
            }
            ImageFormat::Gif => {
                let mut d = GifDecoder::new(source).map_err(err)?;
                dimensions(d.dimensions())?;
                d.set_limits(limits()).map_err(err)?;
                d.into_frames()
            }
            ImageFormat::WebP => {
                let mut d = WebPDecoder::new(source).map_err(err)?;
                dimensions(d.dimensions())?;
                d.set_limits(limits()).map_err(err)?;
                if !d.has_animation() {
                    return Err("expected an animated WebP".into());
                }
                d.into_frames()
            }
            _ => return Err("expected GIF, APNG or animated WebP".into()),
        };
        Ok(Self(frames))
    }
}
impl Iterator for ImageFrames<'_> {
    type Item = Result<(DecodedImage, Duration), String>;
    fn next(&mut self) -> Option<Self::Item> {
        self.0.next().map(|result| {
            let frame = result.map_err(|e| e.to_string())?;
            let delay = Duration::from(frame.delay());
            Ok((DecodedImage(premultiply(frame.into_buffer())?), delay))
        })
    }
}

#[cfg(not(target_arch = "wasm32"))]
mod worker {
    use super::*;
    use std::{
        sync::mpsc::{self, Receiver, SyncSender},
        thread::{self, JoinHandle},
    };
    type Job = (Vec<u8>, mpsc::Sender<Result<DecodedImage, String>>);
    /// A single worker with two pending requests. Dropping the service closes
    /// the queue and joins the worker. No polling thread survives it.
    pub struct ImageLoader {
        jobs: Option<SyncSender<Job>>,
        thread: Option<JoinHandle<()>>,
    }
    impl ImageLoader {
        pub fn new() -> std::io::Result<Self> {
            let (tx, rx) = mpsc::sync_channel::<Job>(2);
            let handle = thread::Builder::new()
                .name("canto-images".into())
                .spawn(move || {
                    for (bytes, reply) in rx {
                        let _ = reply.send(DecodedImage::decode(&bytes));
                    }
                })?;
            Ok(Self {
                jobs: Some(tx),
                thread: Some(handle),
            })
        }
        pub fn try_decode(
            &self,
            data: Vec<u8>,
        ) -> Result<Receiver<Result<DecodedImage, String>>, String> {
            if data.len() > MAX_BYTES {
                return Err("encoded image exceeds budget".into());
            }
            let (tx, rx) = mpsc::channel();
            self.jobs
                .as_ref()
                .unwrap()
                .try_send((data, tx))
                .map_err(|e| e.to_string())?;
            Ok(rx)
        }
    }
    impl Drop for ImageLoader {
        fn drop(&mut self) {
            self.jobs.take();
            if let Some(handle) = self.thread.take() {
                let _ = handle.join();
            }
        }
    }
}
#[cfg(not(target_arch = "wasm32"))]
pub use worker::ImageLoader;

#[cfg(test)]
mod tests {
    use super::*;
    fn encoded(format: ImageFormat) -> Vec<u8> {
        let img = image::RgbImage::from_pixel(3, 2, image::Rgb([245, 10, 5]));
        let mut bytes = Cursor::new(Vec::new());
        img.write_to(&mut bytes, format).unwrap();
        bytes.into_inner()
    }
    #[test]
    fn supported_rasters_and_lru_eviction() {
        let mut cache = ImageCache::new(48);
        for (name, format) in [("a", ImageFormat::Jpeg), ("b", ImageFormat::WebP)] {
            let img = DecodedImage::decode(&encoded(format)).unwrap();
            assert_eq!(img.size(), [3, 2]);
            cache.insert(name.into(), img).unwrap();
        }
        assert_eq!(cache.get("a").unwrap().bytes(), 24);
        cache
            .insert(
                "c".into(),
                DecodedImage::decode(&encoded(ImageFormat::Png)).unwrap(),
            )
            .unwrap();
        assert!(cache.get("b").is_none());
        assert_eq!(cache.resident_bytes(), 48);
        assert!(
            cache
                .insert("a".into(), DecodedImage(Pixmap::new(4, 4).unwrap()))
                .is_err()
        );
        assert!(cache.get("a").is_some());
        assert!(DecodedImage::decode(b"invalid").is_err());
    }
    #[test]
    fn animated_frames_preserve_delay_and_premultiply_alpha() {
        let mut apng = vec![];
        {
            let mut png = png::Encoder::new(&mut apng, 1, 1);
            png.set_color(png::ColorType::Rgba);
            png.set_animated(2, 0).unwrap();
            png.set_frame_delay(1, 10).unwrap();
            let mut writer = png.write_header().unwrap();
            writer.write_image_data(&[255, 0, 0, 128]).unwrap();
            writer.write_image_data(&[0, 0, 255, 255]).unwrap();
            writer.finish().unwrap();
        }
        let mut frames = ImageFrames::new(&apng).unwrap();
        let (first, delay) = frames.next().unwrap().unwrap();
        assert_eq!(delay, Duration::from_millis(100));
        assert_eq!(first.0.data(), [128, 0, 0, 128]);
        assert_eq!(
            (frames.next().unwrap().unwrap().0).0.data(),
            [0, 0, 255, 255]
        );
        assert!(frames.next().is_none());
        let mut gif = vec![];
        {
            let mut encoder = image::codecs::gif::GifEncoder::new(&mut gif);
            for red in [0, 255] {
                encoder
                    .encode_frame(image::Frame::new(image::RgbaImage::from_pixel(
                        2,
                        2,
                        image::Rgba([red, 0, 0, 255]),
                    )))
                    .unwrap();
            }
        }
        assert_eq!(
            ImageFrames::new(&gif)
                .unwrap()
                .collect::<Result<Vec<_>, _>>()
                .unwrap()
                .len(),
            2
        );
    }
    #[cfg(not(target_arch = "wasm32"))]
    #[test]
    fn decoding_survives_errors_and_joins() {
        let loader = ImageLoader::new().unwrap();
        assert!(loader.try_decode(vec![1]).unwrap().recv().unwrap().is_err());
        let reply = loader.try_decode(encoded(ImageFormat::Jpeg)).unwrap();
        drop(loader);
        assert_eq!(reply.recv().unwrap().unwrap().size(), [3, 2]);
    }
    #[test]
    #[ignore = "requires a GPU"]
    fn same_size_updates_reuse_the_texture() {
        let (gpu, _) = crate::window::Gpu::new(&wgpu::Instance::default(), None);
        let mut c = Canvas::new(&gpu);
        let image = DecodedImage::decode(&encoded(ImageFormat::Png)).unwrap();
        image.install(&mut c, "x").unwrap();
        let id = c.image("x").unwrap();
        image.install(&mut c, "x").unwrap();
        assert_eq!(c.image("x").unwrap(), id);
        assert!(c.unload_image("x").unwrap());
        assert!(c.image("x").is_none());
    }
}
