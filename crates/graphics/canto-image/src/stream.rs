use super::{DecodedImage, MAX_BYTES, dimensions, premultiply};
use zune_jpeg::{
    JpegDecoder,
    zune_core::{bytestream::ZCursor, colorspace::ColorSpace, options::DecoderOptions},
};

pub struct JpegPreview {
    pub image: DecodedImage,
    pub complete: bool,
    pub scans: usize,
}
impl DecodedImage {
    /// Supply the complete prefix received so far. Returns None before the
    /// first displayable scan. Each call reads the supplied prefix afresh.
    pub fn jpeg_preview(prefix: &[u8]) -> Result<Option<JpegPreview>, String> {
        if prefix.len() > MAX_BYTES {
            return Err("JPEG exceeds input budget".into());
        }
        if prefix.len() < 2 {
            return Ok(None);
        }
        let opts = DecoderOptions::default()
            .jpeg_set_out_colorspace(ColorSpace::RGBA)
            .set_max_width(16384)
            .set_max_height(16384)
            .jpeg_set_max_scans(128);
        let mut d = JpegDecoder::new_with_options(ZCursor::new(prefix), opts);
        d.set_incremental_mode(true);
        match d.decode_headers() {
            Ok(()) => (),
            Err(e) if e.is_recoverable_eof() => return Ok(None),
            Err(e) => return Err(e.to_string()),
        }
        let (w, h) = d.output_dimensions().ok_or("missing JPEG dimensions")?;
        dimensions((w as u32, h as u32))?;
        let mut data = vec![0; w * h * 4];
        let complete = match d.decode_into(&mut data) {
            Ok(()) => true,
            Err(e) if e.is_recoverable_eof() => {
                if d.decoded_preview_output_bytes() != Some(data.len()) {
                    return Ok(None);
                }
                false
            }
            Err(e) => return Err(e.to_string()),
        };
        let pixels =
            image::RgbaImage::from_raw(w as u32, h as u32, data).ok_or("bad JPEG pixels")?;
        Ok(Some(JpegPreview {
            image: Self(premultiply(pixels)?),
            complete,
            scans: d.decoded_scans().unwrap_or(1),
        }))
    }

    /// Opt-in desktop AVIF helper. Runs the explicitly selected local FFmpeg
    /// executable with pipe-only input and decodes the first video stream.
    #[cfg(not(any(target_arch = "wasm32", target_os = "ios", target_os = "android")))]
    pub fn avif_with_ffmpeg(bytes: &[u8], executable: &std::path::Path) -> Result<Self, String> {
        use std::{
            io::Write,
            process::{Command, Stdio},
        };
        if bytes.len() > MAX_BYTES
            || bytes.get(4..8) != Some(b"ftyp")
            || !matches!(bytes.get(8..12), Some(b"avif" | b"avis"))
        {
            return Err("expected a bounded AVIF image".into());
        }
        let mut process = Command::new(executable)
            .args([
                "-v",
                "error",
                "-nostdin",
                "-max_pixels",
                "16777216",
                "-protocol_whitelist",
                "pipe",
                "-f",
                "mov",
                "-i",
                "pipe:0",
                "-map",
                "0:v:0",
                "-frames:v",
                "1",
                "-pix_fmt",
                "rgba",
                "-f",
                "image2pipe",
                "-c:v",
                "png",
                "pipe:1",
            ])
            .stdin(Stdio::piped())
            .stdout(Stdio::piped())
            .stderr(Stdio::piped())
            .spawn()
            .map_err(|e| e.to_string())?;
        let mut input = process.stdin.take().ok_or("missing AVIF input")?;
        let out = std::thread::scope(|s| {
            let sender = s.spawn(move || input.write_all(bytes));
            let result = process.wait_with_output().map_err(|e| e.to_string())?;
            let written = sender.join().map_err(|_| "AVIF writer failed")?;
            if !result.status.success() {
                return Err(String::from_utf8_lossy(&result.stderr).into_owned());
            }
            if let Err(err) = written
                && err.kind() != std::io::ErrorKind::BrokenPipe
            {
                return Err(err.to_string());
            }
            Ok(result.stdout)
        })?;
        Self::decode(&out)
    }
}

#[test]
fn progressive_scan_produces_preview_before_full_image() {
    let mut bytes = vec![];
    let mut encoder = jpeg_encoder::Encoder::new(&mut bytes, 92);
    encoder.set_progressive(true);
    let data = (0..64 * 64 * 3).map(|i| (i * 23) as u8).collect::<Vec<_>>();
    encoder
        .encode(&data, 64, 64, jpeg_encoder::ColorType::Rgb)
        .unwrap();
    let final_frame = DecodedImage::jpeg_preview(&bytes).unwrap().unwrap();
    assert!(final_frame.complete);
    let preview = DecodedImage::jpeg_preview(&bytes[..bytes.len() / 2])
        .unwrap()
        .unwrap();
    assert!(!preview.complete && preview.scans > 0);
    assert_eq!(preview.image.size(), [64, 64]);
    assert_ne!(preview.image.0.data(), final_frame.image.0.data());
}
#[cfg(not(any(target_arch = "wasm32", target_os = "ios", target_os = "android")))]
#[test]
fn avif_input_is_opt_in_and_bounded() {
    let path = std::path::Path::new("ffmpeg");
    assert!(DecodedImage::avif_with_ffmpeg(b"invalid", path).is_err());
    if let Some(path_to_image) = std::env::var_os("CANTO_AVIF_FIXTURE") {
        let bytes = std::fs::read(path_to_image).unwrap();
        let image = DecodedImage::avif_with_ffmpeg(&bytes, path).unwrap();
        assert_eq!(image.size(), [64, 64]);
        assert!(image.0.pixel(0, 0).unwrap().blue() > 240);
    }
}
