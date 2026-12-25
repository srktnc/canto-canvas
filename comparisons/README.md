# Native rounded tile benchmark

Apple M4 Max, macOS arm64, Metal, Rust 1.100.1, Rust release build at `c4daee7`, Qt benchmark at `175ccf9`. All paths draw 26 × 23 rounded rectangles in 40 columns on black at 1280 × 800 physical pixels, RGBA8, 1× scale.

**Each cell gives p50 / p95 wall time in milliseconds. Lower is better.** We ran each case three times. Each run warmed up 20 frames and measured 120 forced frames. The table reports the median of the three p50s and separately the median of the three p95s. [Per-run results](results.csv) are included for auditing.

| Tiles | Motion | Canto UI batched | Canto UI vector | Canto immediate | egui 0.38.1 | Qt Quick 6.12.1 |
| ---: | --- | ---: | ---: | ---: | ---: | ---: |
| 100 | Static | 0.197 / 0.214 | 0.463 / 0.510 | 0.456 / 0.484 | 0.338 / 0.365 | 0.224 / 0.558 |
| 100 | Group | 0.260 / 0.292 | 0.473 / 0.513 | 0.463 / 0.507 | 0.351 / 0.379 | 0.177 / 0.202 |
| 100 | Tiles | 0.277 / 0.307 | 0.486 / 0.530 | 0.467 / 0.513 | 0.352 / 0.384 | 0.255 / 0.283 |
| 1000 | Static | 0.220 / 0.235 | 3.056 / 3.162 | 2.979 / 3.100 | 1.041 / 1.208 | 0.205 / 0.223 |
| 1000 | Group | 0.274 / 0.307 | 3.054 / 3.153 | 2.971 / 3.068 | 1.034 / 1.120 | 0.190 / 0.221 |
| 1000 | Tiles | 0.432 / 0.561 | 3.162 / 3.318 | 2.968 / 3.090 | 1.053 / 1.153 | 1.033 / 1.486 |

The static case still forces a redraw. Group moves the entire grid by 12 px. Tiles moves adjacent columns in opposite directions using a two-second cycle.

## Retained scene results

The phase 8 medians for 1,000 boxes were 0.347 ms static, 0.423 ms grouped and 0.488 ms individually animated. These earlier results are stored at commit `376942c`. The release candidate measured 0.220, 0.274 and 0.432 ms under the same protocol in a later session. The static and group targets of 0.200 ms remain open. The separate 1 ms goal for individual animation was met in all three runs.

A compatible static leaf group now keeps its instance buffer. The renderer sends parent translation separately. A GPU test verifies that moving a group does not re-upload child geometry and that picking follows the result. The accelerated path issues one instanced box draw, verified at the two endpoints. Timing and input are still handled on the CPU and all benchmarks request full frames. A forced redraw is different from an idle window.

## Virtual list

`cargo run --release --locked --example list -- --bench` measures 120 jumps after 20 warmups on 100,000 generated rows at 1280 × 800 with a GPU completion wait. It validates that 9 to 12 rows intersect the viewport. The three p50 / p95 results in ms were 1.383 / 1.594, 1.377 / 1.608 and 1.394 / 1.615. The medians are **1.383 / 1.608 ms**. This includes text and row content. It is a different workload from the box grid.

## Scope and reproduction

Each interval covers building draw commands, submitting work and waiting for the GPU to finish one frame. Each engine checks the output at two motion endpoints outside the timed region. The tests exclude initial parsing and layout, window presentation, vsync and pixel readback. The workload has no text, input, filters or external images. It cannot predict end-to-end interaction latency, idle power or performance in unrelated applications.

[Canto and egui](egui/README.md) run in rotating order in the same executable. Canto UI uses a retained tree, CSS Grid and keyframes. Canto immediate and egui use direct drawing calls. Both immediate paths compute the same coordinates in Rust. Canto uses wgpu 31 and egui uses wgpu 30. Rounded edge coverage varies slightly by renderer.

```sh
CARGO_TARGET_DIR="$PWD/target" cargo run --release --locked --manifest-path comparisons/egui/Cargo.toml
```

[Qt Quick](qt/README.md) runs in a separate process with PySide6 and a native Metal scene graph. Python updates a single phase value per frame. QML handles all per-tile bindings. Timing includes polish, synchronization, rendering and the GPU completion wait. Qt uses its retained scene graph and can reuse geometry when a group moves. It does not rotate submissions with the Rust paths.

For 1,000 tiles, Qt Quick had the lowest median in the static and group cases. Batched Canto UI had the lowest median with independent animations. These results describe this workload on this machine.
