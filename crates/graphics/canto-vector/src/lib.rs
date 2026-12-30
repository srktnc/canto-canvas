//! Software vector primitives shared by image decoding and typography.
//! No GPU device or window is required.
use resvg::{tiny_skia, usvg};

#[cfg(feature = "glyph")]
mod glyph;
#[cfg(feature = "glyph")]
pub use glyph::Glyph;

/// Parse an SVG with the bundled renderer and return premultiplied RGBA pixels.
/// The encoded input is limited to 64 MiB and the output to 16 megapixels.
pub fn rasterize_svg(data: &[u8]) -> Result<tiny_skia::Pixmap, String> {
    if data.len() > 64 * 1024 * 1024 {
        return Err("encoded image exceeds budget".into());
    }
    let tree = usvg::Tree::from_data(data, &Default::default(), &Default::default())
        .map_err(|e| e.to_string())?;
    let size = tree.size().to_int_size();
    if u64::from(size.width()) * u64::from(size.height()) > 16_777_216 {
        return Err("SVG exceeds texture budget".into());
    }
    let mut map = tiny_skia::Pixmap::new(size.width(), size.height()).ok_or("invalid SVG size")?;
    resvg::render(&tree, tiny_skia::Transform::identity(), &mut map.as_mut());

    Ok(map)
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn svg_rasterizes_or_reports_invalid_input() {
        let icon=br#"<svg xmlns="http://www.w3.org/2000/svg" width="2" height="1"><rect width="2" height="1" fill="red"/></svg>"#;
        let map = rasterize_svg(icon).unwrap();
        assert_eq!(map.data(), &[255, 0, 0, 255, 255, 0, 0, 255]);
        assert!(rasterize_svg(b"not svg").is_err());
        let oversize = br#"<svg xmlns="http://www.w3.org/2000/svg" width="8192" height="4096"/>"#;
        assert!(rasterize_svg(oversize).is_err());
    }
}

#[cfg(feature = "glyph")]
pub mod outline;
