# Native rounded tile benchmark

Apple M4 Max, macOS arm64, Metal, Rust 1.100.1, Rust release build at `1e99518`, Qt benchmark at `175ccf9`. All paths draw 26 × 23 rounded rectangles in 40 columns on black at 1280 × 800 physical pixels, RGBA8, 1× scale.

**Each cell gives p50 / p95 wall time in milliseconds. Lower is better.** We ran each case three times. Each run warmed up 20 frames and measured 120 forced frames. The table reports the median of the three p50s and separately the median of the three p95s. [Per-run results](results.csv) are included for auditing.

| Tiles | Motion | Canto UI + CSS | Canto immediate | egui 0.38.1 | Qt Quick 6.12.1 |
| ---: | --- | ---: | ---: | ---: | ---: |
| 100 | Static | 0.603 / 0.701 | 0.578 / 0.718 | 0.436 / 0.543 | 0.232 / 0.473 |
| 100 | Group | 0.500 / 0.546 | 0.487 / 0.545 | 0.362 / 0.417 | 0.188 / 0.286 |
| 100 | Tiles | 0.491 / 0.532 | 0.475 / 0.513 | 0.356 / 0.385 | 0.301 / 0.408 |
| 1000 | Static | 3.129 / 3.294 | 2.967 / 3.108 | 1.080 / 1.231 | 0.221 / 0.372 |
| 1000 | Group | 3.087 / 3.262 | 2.939 / 3.084 | 1.082 / 1.168 | 0.240 / 0.284 |
| 1000 | Tiles | 3.132 / 3.315 | 2.952 / 3.081 | 1.092 / 1.201 | 1.080 / 1.545 |

The static case still forces a redraw. Group moves the entire grid by 12 px. Tiles moves adjacent columns in opposite directions using a two-second cycle. In the last row Canto's retained and immediate paths differ by 0.180 ms at p50. Both share FemtoVG. Profiling shared path drawing and command submission would help explain the remaining gap. These timings alone cannot identify a particular bottleneck.

## Scope and reproduction

Each interval covers building draw commands, submitting work and waiting for the GPU to finish one frame. Each engine checks the output at two motion endpoints outside the timed region. The tests exclude initial parsing and layout, window presentation, vsync and pixel readback. The workload has no text, input, filters or external images. It cannot predict end-to-end interaction latency, idle power or performance in unrelated applications.

[Canto and egui](egui/README.md) run in rotating order in the same executable. Canto UI uses a retained tree, CSS Grid and keyframes. Canto immediate and egui use direct drawing calls. Both immediate paths compute the same coordinates in Rust. Canto uses wgpu 31 and egui uses wgpu 30. Rounded edge coverage varies slightly by renderer.

```sh
CARGO_TARGET_DIR="$PWD/target" cargo run --release --locked --manifest-path comparisons/egui/Cargo.toml
```


[Qt Quick](qt/README.md) runs in a separate process with PySide6 and a native Metal scene graph. Python updates a single phase value per frame. QML handles all per-tile bindings. Timing includes polish, synchronization, rendering and the GPU completion wait. Qt uses its retained scene graph and can reuse geometry when a group moves. It does not rotate submissions with the Rust paths.

The two fastest median results for 1,000 individually animated tiles differ by just 0.012 ms. That gap is small relative to variation across runs. egui recorded a lower p95 in the same case. For motion of the entire grid, Qt Quick recorded a much lower median than either Rust path.
