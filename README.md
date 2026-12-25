# Canto Canvas

[![Desktop checks](https://github.com/srktnc/canto-canvas/actions/workflows/verify.yml/badge.svg?branch=main)](https://github.com/srktnc/canto-canvas/actions/workflows/verify.yml)
[![Release candidate](https://img.shields.io/badge/release-1.0.0--rc.1-c5afff)](https://github.com/srktnc/canto-canvas/releases/tag/v1.0.0-rc.1)
[![License](https://img.shields.io/badge/license-MIT%20OR%20Apache--2.0-blue)](#license)

[Developer guide](https://srktnc.github.io/canto-canvas/) · [CSS reference](CSS_SUPPORT.md) · [Roadmap](ROADMAP.md) · [Contributing](CONTRIBUTING.md)

A native Rust UI engine that combines XML-style `.ui` files, CSS and custom GPU drawing. Styles are tokenized by cssparser, layout is computed by Taffy and the canvas uses wgpu instancing and FemtoVG. No browser runtime is required.

![Motion Studio with animated curves, a transport bar and live style controls](docs/motion-studio.png)

## Run from source

Use stable Rust and a desktop GPU with a wgpu-compatible driver. The release candidate is available from GitHub. The project has been exercised on Apple silicon macOS. See [verification and platform limits](docs/release.md) before using it in production.

```sh
git clone https://github.com/srktnc/canto-canvas.git
cd canto-canvas
cargo run --locked --release
```

To add the engine to an existing Cargo project, pin the Git tag in your dependencies.

```toml
[dependencies]
canto-canvas = { git = "https://github.com/srktnc/canto-canvas.git", tag = "v1.0.0-rc.1" }
```

## Explore the release candidate

| Goal | Entry point |
| --- | --- |
| Edit and export an animated component | [Canto Studio](docs/studio.md) · `cargo run --release --features desktop --bin canto-studio` |
| Build a typed UI using signals | [CLI and compiler](docs/components.md) · `cargo run --bin canto -- new counter` |
| Use the language server | [VS Code setup](editors/vscode/README.md) · `canto lsp` |
| Explore controls and text editing | [Widget Gallery](docs/widgets.md) · `cargo run --release --example gallery` |
| Scroll 100,000 records | [Color Atlas](docs/widgets.md#color-atlas) · `cargo run --release --example list` |
| Animate curves, springs and particles | [Kinetic Bloom](docs/styles.md) · `cargo run --release --example motion` |
| Keep a translucent panel above other applications | [Canto Float](examples/floating/main.rs) · `cargo run --release --example floating` |
| Try native menus and windows | [Desktop services](docs/release.md#native-services) · `cargo run --features desktop --example desktop` |

![Canto Studio postcard editor](docs/studio.png)

## Try Motion Studio

Use stable Rust and a wgpu-compatible graphics adapter. Development and GPU verification used Apple silicon macOS.

```sh
cargo run --release --locked -- --live
```

Edit [studio.ui](demo/studio.ui) or [studio.css](demo/studio.css) and save. Live mode checks the two files every 300 ms in the window event loop, including during paused playback. A failed edit keeps the last working view and reports the error in the terminal. A valid replacement keeps the application model and restarts the CSS entrance. Omit `--live` for a build that uses the embedded files.

| Control | Action |
| --- | --- |
| Space | Pause or resume the artwork |
| R | Replay the CSS entrance |
| T | Switch between the dark and light themes |
| I or F1 | Inspect element bounds, styles, motion and CPU draw history |
| Drag the timeline | Scrub the 12-second loop |
| Scroll wheel | Scroll content in an overflowing container |

## Draw with CSS and Rust

```xml
<Window>
    <Button id="play" class="control">Play</Button>
</Window>
```

```css
:root { --accent: oklch(77% 0.13 290); }
Window { align-items: center; justify-content: center; }
.control {
    padding: 12px 24px;
    background: var(--accent);
    color: #181626;
    border-radius: 12px;
    transition: transform 180ms ease-out;
}
.control:hover { transform: translateY(-3px); }
.control:active { transform: scale(0.96); }
```

Parse with `Ui::parse`, call `try_layout` in logical pixels and draw inside `Canvas::frame`. Forward pointer events to `Ui::pointer` and handle `Action::Click` and `Action::Slide`. Include `ui.animating()` in the scene redraw decision. [Motion Studio](demo/main.rs) shows the wiring.

The [CSS reference](CSS_SUPPORT.md) documents all seven areas of the engine. The [test catalog](tests/css_coverage.rs) checks one accepted declaration for each of 250 standard property names and one Canto extension. This is a deliberately limited CSS implementation. It does not guarantee browser-compatible behavior for every value.

## Explore the rendering stages

| Command | Demonstration |
| --- | --- |
| `cargo run --example clear` | Window, resizing and a wgpu clear pass |
| `cargo run --example paint` | Gradients and embedded fonts |
| `cargo run --example layout` | A minimal [view](examples/layout/view.ui) and [stylesheet](examples/layout/style.css) |
| `cargo run --example visual` | [Three CSS posters](docs/color-studies.png) using gradients, blur, masks and blending |
| `cargo run --release --example shader` | Aurora, a live WGSL texture. Move the pointer, press P for perspective or Space to pause |
| `cargo run -- --snapshot target/entrance.png wave 200` | Deterministic GPU still at 200 ms. Use wave, orbit or bloom. Append inspect or light for those modes |

![Aurora on a projected GPU surface](docs/aurora-plane.png)

## Floating windows

Run `cargo run --release --example floating` for a standalone, borderless palette. Drag the header, adjust transparency with the slider or arrow keys, toggle always-on-top with **Sabit / Sabitle**, and press Escape to close. Only the background fades. At 100% transparency the controls stay visible and the panel still receives input.

Use `Window::default_attributes().with_transparent(true)` with `Canvas::transparent_frame` and an alpha-bearing background color. The operating system composites your application over real windows. A compositor and surface with transparency support are required. Verified on macOS with Metal.

## Rendering and partial updates

By default, runs of at least 16 adjacent, compatible leaf boxes share one instanced GPU draw. The shader supports solid fills, a uniform solid border and a uniform corner radius. Translation, rotation and uniform scaling are supported. Text, images, custom canvases, effects, clipped groups and more complex shapes retain the vector path. The first UI draw must precede mutable raw vector access in the frame. Direct `Canvas::rect` calls keep their existing arbitrary-paint behavior.

Use `Canvas::set_batching(false)` for a vector reference. After a frame, `Canvas::batch_stats()` reports box draws, instances and uploaded instances. For a static group of eligible leaves the renderer keeps child geometry resident and animates the parent translation with a GPU uniform. The active style list limits per-frame evaluation and transformed hit testing resolves child coordinates on demand. The canvas retains the latest batch in a reusable buffer and only uploads the span from the first changed instance through the last. A changed output format or a larger allocation invalidates this cache.

For an initialized persistent texture, `Canvas::frame_region` accepts a logical damage rectangle. Include the old and new positions of moving elements plus effect margins. It clips rasterization to the damaged pixels while still running the draw callback for the full logical viewport. Custom vector callbacks must preserve that clip. Use `Canvas::frame` for swapchain images, first draws and resizes.

The public `Canvas::vg` field now dereferences to the FemtoVG canvas through `Vectors`. Existing method calls work unchanged. Code taking ownership of the raw field needs adjustment.

## Verify and measure

```sh
cargo fmt --check
cargo clippy --locked --all-targets -- -D warnings
cargo test --locked --all-targets
cargo test --locked --lib -- --ignored
cargo run --release --locked --example bench
```

The ignored GPU tests cover WGSL error recovery, image reuse, batch ordering, partial updates and fallback rendering. See [benchmark results and reproduction steps](comparisons/README.md) for a separate matched workload.

## License

Source is available under either the [MIT license](LICENSE-MIT) or [Apache License 2.0](LICENSE-APACHE). Inter and DM Serif Display are bundled under the SIL Open Font License. See [Inter](fonts/inter.txt) and [DM Serif Display](fonts/dmserifdisplay.txt).
