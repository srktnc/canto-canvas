# Canto Canvas

[![Desktop checks](https://github.com/srktnc/canto-canvas/actions/workflows/verify.yml/badge.svg?branch=main)](https://github.com/srktnc/canto-canvas/actions/workflows/verify.yml)
[![Release candidate](https://img.shields.io/badge/release-1.0.0--rc.2-c5afff)](https://github.com/srktnc/canto-canvas/releases/tag/v1.0.0-rc.2)
[![License](https://img.shields.io/badge/license-MIT%20OR%20Apache--2.0-blue)](#license)

[Developer guide](https://srktnc.github.io/canto-canvas/) · [CSS reference](CSS_SUPPORT.md) · [Roadmap](ROADMAP.md) · [Contributing](CONTRIBUTING.md)

A native Rust UI engine that combines XML-style `.ui` files, CSS and custom GPU drawing. Styles are tokenized by cssparser, layout is computed by Taffy and the canvas uses wgpu instancing and FemtoVG. No browser runtime is required.

![Canto Studio editing a layered poster](docs/studio.png)

## Build a native interface

The development workspace includes shadcn styles by default. The [design package](crates/design/canto-shadcn/README.md) shares color roles and control states between XML/CSS views and native Rust panels. Choose the minimal features you need with `default-features = false`.

| Release planner | Canto Forge |
| --- | --- |
| [![Release planner](docs/planner.png)](examples/shadcn.rs) | [![Dockable scene panels](docs/workbench.png)](examples/workbench/main.rs) |
| `cargo run --example shadcn` | `cargo run --example workbench` |

Try [Marea](examples/marea/README.md) with `cargo run --release --example marea` to edit an animated GPU print using RJX controls.

For typed state, computed values and two-way input, start with [Inbox.rjx](crates/language/canto-rjx/Inbox.rjx). The [RJX language guide](crates/language/canto-rjx/README.md) lists the supported Rust expression subset. Run the following from the development checkout.

```sh
cargo run --locked -p canto-cli --bin canto -- check crates/language/canto-rjx/Inbox.rjx --json
cargo run --locked -p canto-studio --features desktop
```

[Render and glyph measurements](comparisons/render3/README.md) · [CSS and Chrome checks](comparisons/css3/README.md) · [RJX compile and token samples](comparisons/rjx2/README.md) · [Studio tools](docs/studio.md) · [Platform limits](docs/qualification.md)

See the [workspace map](docs/workspace.md) for package boundaries, optional features and isolated builds.

## Run from source

Use stable Rust and a desktop GPU with a wgpu-compatible driver. The release candidate is available from GitHub. The project has been exercised on Apple silicon macOS. See [verification and platform limits](docs/release.md) before using it in production.

```sh
git clone https://github.com/srktnc/canto-canvas.git
cd canto-canvas
cargo run --locked --release --bin canto-canvas
```

To add the engine to an existing Cargo project, pin the Git tag in your dependencies.

```toml
[dependencies]
canto-canvas = { git = "https://github.com/srktnc/canto-canvas.git", tag = "v1.0.0-rc.2" }
```

## Try the development branch

Run `cargo run --release --example lab` for Canto Lab. Switch palettes, change the heading style, drag the sliders or press F2 for frame counters. The sample uses live CSS overrides, routed input and a mixed-style paragraph.

[Application API and events](docs/runtime.md) · [Rendering and assets](docs/rendering.md) · [Rich text and motion](docs/text-motion.md)

```rust
use canto_canvas::prelude::*;

fn main() -> Result<(), String> {
    let ui = Ui::parse(
        "<Window><Button id='save'>Save</Button><Text id='status'>Ready</Text></Window>",
        &canto_canvas::shadcn::DARK.application("Window{padding:24px;gap:12px;background:var(--cn-bg);color:var(--cn-fg)} Button{height:48px}"),
    )?;
    App::from_ui(ui).title("Notes").size(640, 420)
        .on_click("save", |ui| { ui.set_text("status", "Saved"); })
        .run()
}
```

This example changes the status label in memory. The APIs above require the development branch.

[Engine integration guide](docs/engine.md) · [SDL3, GLFW and Bevy](integrations/README.md) · [Language bindings](bindings/README.md) · [Measured results](comparisons/engine/summary.csv)

![Canto Studio material graph and shader preview](docs/material-graph.png)

The following examples require the main branch. The RC2 tag above preserves the earlier API.

| Demo | Command |
| --- | --- |
| [Host-owned wgpu HUD](docs/embedding.md) | `cargo run --locked --example host` |
| [Journal and live components](docs/application.md) | `cargo run --example app` |
| [Liquid Light and live shaders](docs/graphics.md) | `cargo run --example materials` |
| [Orbit, touch and WebGPU](docs/portable.md) | `cargo run --example portable` |
| [Studio 3.0](docs/studio.md) | `cargo run --features desktop --bin canto-studio` |

See [data controls, graphs and terminal sessions](docs/data-widgets.md) and [local editor tools](docs/portable.md#local-tools).

## New in RC2

| Application | Run |
| --- | --- |
| [Canto Launch](docs/desktop.md) | `cargo run --release --features desktop --example launcher` |
| [Wave Deck](docs/desktop.md#wave-deck) | `cargo run --release --features audio --example player` |
| [Canto Code](docs/widgets.md) | `cargo run --release --features code --example code` |
| [Aster dashboard](docs/styles.md) | `cargo run --release --example dashboard` |
| [Canto Forge](docs/widgets.md) | `cargo run --release --example workbench` |
| [Studio 2.0 source mode](docs/studio.md) | `cargo run --release --features desktop --bin canto-studio -- --source` |

Linux users building with audio need ALSA development packages. See [the three-platform workflow](.github/workflows/verify.yml) for the complete build checks. The [roadmap](ROADMAP.md) distinguishes implemented features from remaining work.

![Canto Forge with an editable isometric scene](docs/workbench.png)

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

The [CSS reference](CSS_SUPPORT.md) documents all seven areas of the engine. The [test catalog](tests/css_coverage.rs) checks one accepted declaration for each of 314 CSS property names including legacy aliases, 42 separately tracked draft names and one Canto extension. This is a deliberately limited CSS implementation. It does not guarantee browser-compatible behavior for every value.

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

## Retained rendering

For an offscreen UI with CSS animation, `ui::SurfaceCache::render` tracks the previous visual state. It redraws simple animated leaves within the union of their old and new bounds. It reuses clean frames and conservatively repaints larger changes. `ui::SurfacePool` bounds idle RGBA8 textures by byte budget. Custom Canvas callbacks use the ordinary frame API.

`ui::layout_previews` lays out independent viewport sizes on up to four workers. A single tree retains its own thread and text context. `paint::Atlas` packs equally sized sprite cells with edge gutters. For procedural GPU animation, see [10,000 tracks](examples/tracks.rs). This operation has different performance characteristics from the [CSS workload](comparisons/README.md).

## Shared primitives

The [canto-core](crates/foundation/canto-core/src/lib.rs) workspace member contains reactive state, virtual scrolling and rectangle geometry without window or GPU dependencies. The original `canto_canvas::reactive`, `canto_canvas::virtual_list` and `canto_canvas::paint::Rect` paths remain available. Use `cargo test -p canto-core -p canto-reactive -p canto-virtual-list` to test the core in isolation.

## Verify and measure

```sh
cargo fmt --all --check
cargo clippy --workspace --locked --all-features --all-targets -- -D warnings
cargo test --workspace --locked --all-features --all-targets
cargo test --workspace --locked --all-features --all-targets -- --ignored --test-threads=1
cargo run --release --locked --example bench
```

The ignored GPU tests cover WGSL error recovery, image reuse, batch ordering, partial updates and fallback rendering. See [benchmark results and reproduction steps](comparisons/README.md) for a separate matched workload.

## License

Adapted shadcn/ui components include the [MIT notice](crates/design/canto-shadcn/src/licenses/shadcn-MIT.txt). Preserve it when distributing the styles.

Source is available under either the [MIT license](LICENSE-MIT) or [Apache License 2.0](LICENSE-APACHE). Inter and DM Serif Display are bundled under the SIL Open Font License. See [Inter](fonts/inter.txt) and [DM Serif Display](fonts/dmserifdisplay.txt).
