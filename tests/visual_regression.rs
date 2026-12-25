//! Explicit offscreen comparisons for a development machine with a GPU.
//! Run with cargo test --all-features --test visual_regression -- --ignored.
use std::{io::Cursor, process::Command};

fn rgba(bytes: &[u8]) -> ((u32, u32), Vec<u8>) {
    let mut reader = png::Decoder::new(Cursor::new(bytes)).read_info().unwrap();
    let mut pixels = vec![0; reader.output_buffer_size().unwrap()];
    let info = reader.next_frame(&mut pixels).unwrap();
    assert_eq!(info.color_type, png::ColorType::Rgba);
    pixels.truncate(info.buffer_size());
    ((info.width, info.height), pixels)
}
fn check(bin: &str, reference: &[u8], scene: &str) {
    let path = std::env::temp_dir().join(format!(
        "canto-{scene}-{}-{}.png",
        std::process::id(),
        std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .unwrap()
            .as_nanos()
    ));
    assert!(
        Command::new(bin)
            .arg("--snapshot")
            .arg(&path)
            .status()
            .unwrap()
            .success()
    );
    let (size, actual) = rgba(&std::fs::read(&path).unwrap());
    std::fs::remove_file(path).unwrap();
    let (expected_size, expected) = rgba(reference);
    assert_eq!(size, expected_size);
    let failed = actual
        .as_chunks::<4>()
        .0
        .iter()
        .zip(expected.as_chunks::<4>().0.iter())
        .filter(|(a, b)| a.iter().zip(*b).any(|(x, y)| x.abs_diff(*y) > 12))
        .count();
    assert!(
        failed * 1000 <= actual.len() / 4,
        "{scene}: {failed} pixels exceeded tolerance"
    );
}
#[test]
#[ignore = "requires GPU and matching rasterization"]
fn motion_studio() {
    check(
        env!("CARGO_BIN_EXE_canto-canvas"),
        include_bytes!("../docs/motion-studio.png"),
        "motion",
    );
}

#[cfg(feature = "desktop")]
#[test]
#[ignore = "requires GPU and matching rasterization"]
fn visual_editor() {
    check(
        env!("CARGO_BIN_EXE_canto-studio"),
        include_bytes!("../docs/studio.png"),
        "editor",
    );
}
