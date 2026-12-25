# Canto Canvas

A native Rust UI engine built in small runnable steps.

- `cargo run --example clear` — a resizable winit window and a wgpu clear pass.
- `cargo run --example paint` — vector fills and DPI-aware text using FemtoVG on wgpu.

The bundled Inter and DM Serif Display fonts retain their SIL Open Font Licenses in `fonts/`.

Pass a PNG path to the paint example to render offscreen, e.g. `cargo run --example paint -- target/title.png`.

- `cargo run --example layout` — parse a .ui tree and a CSS subset, then lay it out with Taffy.

Run `cargo run` for the live animation or `cargo run -- --snapshot target/orbit.png orbit` for a GPU still. Forms: wave, orbit, bloom.
