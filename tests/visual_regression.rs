//! Explicit offscreen comparisons for a development machine with a GPU.
//! Run with cargo test --all-features --test visual_regression -- --ignored.
#[path = "support/visual.rs"]
mod visual;

#[test]
#[ignore = "requires GPU and matching rasterization"]
fn motion_studio() {
    visual::check(
        env!("CARGO_BIN_EXE_canto-canvas"),
        include_bytes!("../docs/motion-studio.png"),
        "motion",
    );
}
