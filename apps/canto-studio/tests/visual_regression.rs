//! Explicit offscreen comparisons for a development machine with a GPU.
//! Run with cargo test --all-features --test visual_regression -- --ignored.
#![cfg(feature = "desktop")]
#[path = "../../../tests/support/visual.rs"]
mod visual;

#[test]
#[ignore = "requires GPU and matching rasterization"]
fn visual_editor() {
    visual::check(
        env!("CARGO_BIN_EXE_canto-studio"),
        include_bytes!("../../../docs/studio.png"),
        "editor",
    );
}
