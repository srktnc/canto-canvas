//! Pixel comparisons for deterministic snapshots. Always compare at native size.
use super::Result;
use image::{ImageFormat, RgbaImage};
use serde_json::json;
use std::{fs::File, io::BufWriter, path::Path};
fn load(path: &str) -> Result<RgbaImage> {
    let mut reader = image::ImageReader::open(path)?.with_guessed_format()?;
    if reader.format() != Some(ImageFormat::Png) {
        return Err("expected PNG input".into());
    }
    let mut limits = image::Limits::default();
    limits.max_image_width = Some(8192);
    limits.max_image_height = Some(8192);
    limits.max_alloc = Some(128 * 1024 * 1024);
    reader.limits(limits);
    let image = reader.decode()?;
    if u64::from(image.width()) * u64::from(image.height()) > 16_777_216 {
        return Err("image exceeds pixel limit".into());
    }
    Ok(image.into_rgba8())
}
pub fn run(reference: &str, actual: &str, args: &[&str]) -> Result<()> {
    let (fields, rest) = args.as_chunks::<2>();
    if !rest.is_empty() {
        return Err("missing comparison option value".into());
    }
    let (mut tolerance, mut budget, mut output) = (0u8, 0u64, None);
    for pair in fields {
        match pair {
            ["--tolerance", n] => tolerance = n.parse()?,
            ["--max-changed", n] => budget = n.parse()?,
            ["--diff", file]
                if Path::new(file).extension().and_then(|s| s.to_str()) == Some("png") =>
            {
                output = Some(*file)
            }
            _ => return Err("expected --tolerance N, --max-changed N or --diff NEW.png".into()),
        }
    }
    let a = load(reference)?;
    let b = load(actual)?;
    if a.dimensions() != b.dimensions() {
        println!(
            "{}",
            json!({"ok":false,"reference":a.dimensions(),"actual":b.dimensions(),"error":"dimension mismatch"})
        );
        return Err("dimension mismatch".into());
    }
    let (w, h) = a.dimensions();
    let mut diff = output.map(|_| RgbaImage::new(w, h));
    let (mut left, mut top, mut right, mut bottom) = (w, h, 0, 0);
    let (mut count, mut max_delta) = (0u64, 0u8);
    for ((x, y, first), second) in a.enumerate_pixels().zip(b.pixels()) {
        let delta = first
            .0
            .into_iter()
            .zip(second.0)
            .map(|(a, b)| a.abs_diff(b))
            .max()
            .unwrap();
        max_delta = max_delta.max(delta);
        if delta > tolerance {
            count += 1;
            left = left.min(x);
            top = top.min(y);
            right = right.max(x + 1);
            bottom = bottom.max(y + 1);
            if let Some(png) = &mut diff {
                png.put_pixel(x, y, image::Rgba([255, 48, 102, 255]));
            }
        }
    }
    if let (Some(png), Some(dest)) = (diff, output) {
        let mut file = BufWriter::new(File::create_new(dest)?);
        png.write_to(&mut file, ImageFormat::Png)?;
        std::io::Write::flush(&mut file)?;
    }
    let bounds = if count > 0 {
        Some([left, top, right - left, bottom - top])
    } else {
        None
    };
    println!(
        "{}",
        json!({"ok":count<=budget,"width":w,"height":h,"changed":count,"maxDelta":max_delta,"bounds":bounds,"fraction":count as f64/(w*h) as f64,"tolerance":tolerance,"budget":budget})
    );
    if count > budget {
        return Err("pixel budget exceeded".into());
    }
    Ok(())
}
