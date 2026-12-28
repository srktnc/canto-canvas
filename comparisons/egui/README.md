# Canto Canvas and egui · rounded tile workload

From the Canto Canvas repository root, run the standalone crate in release mode.

```sh
CARGO_TARGET_DIR="$PWD/target" cargo run --release --locked --manifest-path comparisons/egui/Cargo.toml
```

Append `-- target/egui-check` to save one PNG per path and scene at the second validation timestamp. The benchmark always validates GPU pixels, even when no files are saved. The separate manifest and lockfile keep egui out of the application.

## What gets drawn

Each run forces a full redraw onto an offscreen 1280 × 800 RGBA8Unorm texture at 1× scale. The scene contains 100 or 1,000 opaque lavender rectangles on black, each 26 × 23 pixels with a 5 px corner radius. Tiles start at (40, 50), in 40 columns with 4 px gaps. All tiles remain in view.

| Scene | Motion over a two-second cycle |
| --- | --- |
| Static | No movement |
| Group | The grid moves down 12 px in one second and returns in one second |
| Tiles | Adjacent columns move in opposite directions, using a separate CSS animation per tile on the retained path |

| Output label | Timed rendering path |
| --- | --- |
| `canto-ui` | Canto’s retained tree, CSS animation evaluation and an instanced wgpu box pass |
| `canto-vector` | Same retained tree and animation clock with `Canvas::set_batching(false)` to force FemtoVG |
| `canto-canvas` | Direct Canto `Canvas::rect` calls and FemtoVG submission |
| `egui` | egui 0.38.1 `Context::run_pass`, `Painter::rect_filled`, tessellation, texture updates and egui-wgpu submission |

The two immediate drawing paths share the same Rust coordinates. The retained path uses CSS Grid and keyframes. The test disables egui pixel snapping for rectangles and dithering to preserve subpixel movement and solid colors. Each renderer keeps its own edge antialiasing. Canto uses wgpu 31, egui-wgpu uses wgpu 30. The program checks device name, backend, vendor and device IDs before recording.

## Measurement

For each scene and count, all four paths first render at 0 and 1 seconds. The program reads pixels back to check every tile's center and four interior samples, its rounded corner, horizontal and vertical gaps, and total painted area. Small differences in edge coverage are expected.

After 20 warm-up frames per path, each row reports nearest-rank p50 and p95 over 120 frames in milliseconds. The synthetic animation clock advances by 1/60 second per sample. Path order rotates each frame. Timing starts before command generation and ends after GPU completion via `Device::poll`. A single frame is in flight at a time.

The measurements exclude startup, parsing, initial layout, readback, PNG encoding, window presentation and vsync. They describe this specific forced-redraw workload. They do not measure idle cost, text or input performance, end-to-end application FPS, or GPU-only time. Record the hardware, run conditions and Git commit alongside any published results.

## Optional vector backends

On Apple silicon, add `--features vello,skia` to include Vello GPU 0.5 and Skia Graphite 0.159 with Metal. Both run in the same rotation with the same endpoint pixel tests. The Vello GPU backend uses wgpu 30 on the egui device, reuses a rounded path and rebuilds its scene using translations. Graphite records antialiased round rectangles and submits synchronously. Canto UI retains its tree. Compare the direct and retained paths separately. Neither general vector engine is tested on arbitrary SVGs by this workload. Default features keep the historical four-path harness available.
