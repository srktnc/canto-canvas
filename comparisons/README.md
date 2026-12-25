# Native rounded tile benchmark

Apple M4 Max, macOS arm64, Metal, Rust 1.100.1, Rust release build at `730a3f0`, Qt benchmark at `175ccf9`. All paths draw 26 × 23 rounded rectangles in 40 columns on black at 1280 × 800 physical pixels, RGBA8, 1× scale.

**Each cell gives p50 / p95 wall time in milliseconds. Lower is better.** We ran each case three times. Each run warmed up 20 frames and measured 120 forced frames. The table reports the median of the three p50s and separately the median of the three p95s. [Per-run results](results.csv) are included for auditing.

| Tiles | Motion | Canto UI batched | Canto UI vector | Canto immediate | egui 0.38.1 | Qt Quick 6.12.1 |
| ---: | --- | ---: | ---: | ---: | ---: | ---: |
| 100 | Static | 0.267 / 0.380 | 0.485 / 0.528 | 0.465 / 0.499 | 0.349 / 0.391 | 0.191 / 0.735 |
| 100 | Group | 0.324 / 0.478 | 0.485 / 0.528 | 0.468 / 0.541 | 0.350 / 0.374 | 0.174 / 0.197 |
| 100 | Tiles | 0.328 / 0.467 | 0.485 / 0.544 | 0.465 / 0.550 | 0.357 / 0.462 | 0.239 / 0.284 |
| 1000 | Static | 0.347 / 0.435 | 3.163 / 3.238 | 2.970 / 3.068 | 1.086 / 1.160 | 0.173 / 0.206 |
| 1000 | Group | 0.423 / 0.577 | 3.159 / 3.250 | 2.971 / 3.061 | 1.080 / 1.211 | 0.174 / 0.193 |
| 1000 | Tiles | 0.488 / 0.657 | 3.228 / 3.311 | 2.985 / 3.097 | 1.073 / 1.153 | 1.017 / 1.434 |

The static case still forces a redraw. Group moves the entire grid by 12 px. Tiles moves adjacent columns in opposite directions using a two-second cycle.

## What changed in phase 8

With 1,000 individual CSS animations, median wall time fell from **3.228 to 0.488 ms** when batching was enabled. That is 84.9% less time per forced frame in the same executable. The three batched p50s were 0.448, 0.488 and 0.489 ms. The batched p95 was 0.657 ms. All three runs met the 1 ms median target.

A CPU sample of the original benchmark showed repeated rounded-path construction, Bézier tessellation and memory allocation. The accelerated path submits compatible sibling boxes as instances of a single quad. The GPU transforms the vertices and computes the signed distances for fill and border coverage. CSS timelines and hit testing still run on the CPU. The benchmark verifies one box draw per batched UI frame and zero box draws for the forced vector path. Both redraw the entire target. Partial redraw is disabled in these measurements.

At the captured one-second endpoint, the vector reference matched the pre-optimization images. The batched images differed on 28 edge pixels per rounded tile, with no changes between solid interior and background pixels. The three application snapshots were byte-identical to the pre-optimization versions.

## Scope and reproduction

Each interval covers building draw commands, submitting work and waiting for the GPU to finish one frame. Each engine checks the output at two motion endpoints outside the timed region. The tests exclude initial parsing and layout, window presentation, vsync and pixel readback. The workload has no text, input, filters or external images. It cannot predict end-to-end interaction latency, idle power or performance in unrelated applications.

[Canto and egui](egui/README.md) run in rotating order in the same executable. Canto UI uses a retained tree, CSS Grid and keyframes. Canto immediate and egui use direct drawing calls. Both immediate paths compute the same coordinates in Rust. Canto uses wgpu 31 and egui uses wgpu 30. Rounded edge coverage varies slightly by renderer.

```sh
CARGO_TARGET_DIR="$PWD/target" cargo run --release --locked --manifest-path comparisons/egui/Cargo.toml
```

[Qt Quick](qt/README.md) runs in a separate process with PySide6 and a native Metal scene graph. Python updates a single phase value per frame. QML handles all per-tile bindings. Timing includes polish, synchronization, rendering and the GPU completion wait. Qt uses its retained scene graph and can reuse geometry when a group moves. It does not rotate submissions with the Rust paths.

Qt Quick had the lowest median in the static and group cases at both sizes and in the 100-tile individual case. Batched Canto UI had the lowest median in the 1,000-tile individual case. Use the per-run data when comparing the tails.
