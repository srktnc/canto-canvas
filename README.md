# Canto Canvas

A native Rust UI engine that combines XML-style `.ui` files, CSS and custom GPU drawing. Styles are tokenized by cssparser, layout is computed by Taffy and the canvas draws with FemtoVG on wgpu. No browser runtime is required.

![Motion Studio with animated curves, a transport bar and live style controls](docs/motion-studio.png)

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

The [CSS reference](CSS_SUPPORT.md) documents all seven areas of the engine. The [test catalog](tests/css_coverage.rs) checks one accepted declaration for each of 152 standard property names and one Canto extension. This is a deliberately limited CSS implementation. It does not guarantee browser-compatible behavior for every value.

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

## Verify and measure

```sh
cargo fmt --check
cargo clippy --locked --all-targets -- -D warnings
cargo test --locked --all-targets
cargo test --locked --lib -- --ignored
cargo run --release --locked --example bench
```

The ignored test needs a GPU. It verifies WGSL error recovery and native image reuse. See [benchmark results and reproduction steps](comparisons/README.md) for a separate matched workload.

Inter and DM Serif Display are bundled under the SIL Open Font License. See [Inter](fonts/inter.txt) and [DM Serif Display](fonts/dmserifdisplay.txt).
