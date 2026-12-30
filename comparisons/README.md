# Native rounded tile benchmark

See [the 307–326 run](render3/README.md) for the newer six-engine comparison, experimental indirect rendering and glyph probes. The RC2 results below describe the earlier renderer.

Apple M4 Max, macOS arm64, Metal, Rust 1.100.1, Rust release build from the RC2 development tree at `5c0d5ac`, Qt benchmark at `17ce3da`. All paths draw 26 × 23 rounded rectangles in 40 columns on black at 1280 × 800 physical pixels, RGBA8, 1× scale.

**Each cell gives p50 / p95 wall time in milliseconds. Lower is better.** We ran each case three times. Each run warmed up 20 frames and measured 120 forced frames. The table reports the median of the three p50s and separately the median of the three p95s. [Per-run results](results.csv) are included for auditing.

| Tiles | Motion | Canto UI batched | Canto UI vector | Canto immediate | egui 0.38.1 | Qt Quick 6.12.1 |
| ---: | --- | ---: | ---: | ---: | ---: | ---: |
| 100 | Static | 0.200 / 0.246 | 0.470 / 0.609 | 0.457 / 0.577 | 0.364 / 0.456 | 0.238 / 0.445 |
| 100 | Group | 0.271 / 0.366 | 0.474 / 0.582 | 0.456 / 0.558 | 0.353 / 0.480 | 0.233 / 0.289 |
| 100 | Tiles | 0.283 / 0.429 | 0.482 / 0.638 | 0.468 / 0.572 | 0.358 / 0.581 | 0.320 / 0.441 |
| 1000 | Static | 0.245 / 0.365 | 3.125 / 3.544 | 2.975 / 3.324 | 1.255 / 1.699 | 0.364 / 0.468 |
| 1000 | Group | 0.360 / 0.562 | 3.116 / 3.447 | 2.954 / 3.226 | 1.244 / 1.577 | 0.354 / 0.400 |
| 1000 | Tiles | 0.618 / 0.872 | 3.297 / 3.685 | 2.976 / 3.228 | 1.235 / 1.568 | 1.176 / 1.787 |

The static case still forces a redraw. Group moves the entire grid by 12 px. Tiles moves adjacent columns in opposite directions using a two-second cycle.

## Retained scene results

The 0.200 ms goals for 1,000 static and grouped tiles remain open. Independent CSS motion remains below the 1 ms median target. The [first release candidate](https://github.com/srktnc/canto-canvas/blob/v1.0.0-rc.1/comparisons/README.md) has its own baseline. These measurements were collected in separate sessions, so do not infer a regression or improvement solely from changes between the tables.

A compatible static leaf group now keeps its instance buffer. The renderer sends parent translation separately. A GPU test verifies that moving a group does not re-upload child geometry and that picking follows the result. The accelerated path issues one instanced box draw, verified at the two endpoints. Timing and input are still handled on the CPU and all benchmarks request full frames. A forced redraw is different from an idle window.

## Virtual list

`cargo run --release --locked --example list -- --bench` measures 120 jumps after 20 warmups on 100,000 generated rows at 1280 × 800 with a GPU completion wait. It validates that 9 to 12 rows intersect the viewport. The three p50 / p95 results in ms were 1.614 / 2.279, 1.613 / 2.154 and 1.542 / 1.942. The medians are **1.613 / 2.154 ms**. This includes text and row content. It is a different workload from the box grid.

## Scope and reproduction

Each interval covers building draw commands, submitting work and waiting for the GPU to finish one frame. Each engine checks the output at two motion endpoints outside the timed region. The tests exclude initial parsing and layout, window presentation, vsync and pixel readback. The workload has no text, input, filters or external images. It cannot predict end-to-end interaction latency, idle power or performance in unrelated applications.

[Canto and egui](egui/README.md) run in rotating order in the same executable. Canto UI uses a retained tree, CSS Grid and keyframes. Canto immediate and egui use direct drawing calls. Both immediate paths compute the same coordinates in Rust. Canto uses wgpu 31 and egui uses wgpu 30. Rounded edge coverage varies slightly by renderer.

```sh
CARGO_TARGET_DIR="$PWD/target" cargo run --release --locked --manifest-path comparisons/egui/Cargo.toml
```

[Qt Quick](qt/README.md) runs in a separate process with PySide6 and a native Metal scene graph. Python updates a single phase value per frame. QML handles all per-tile bindings. Timing includes polish, synchronization, rendering and the GPU completion wait. Qt uses its retained scene graph and can reuse geometry when a group moves. It does not rotate submissions with the Rust paths.

For 1,000 tiles the batched path recorded the lowest p50 for static and individually animated scenes. Qt Quick recorded a lower p50 and p95 with grouped movement. The group p50 difference of 0.006 ms is too small to treat as a decisive win.

## Additional application workloads

These results have different timing boundaries. No cross-workload speed ranking is implied. The four programs run 20 warmups and 120 samples per run. Each cell is the median of three per-run percentiles.

| Command after building release examples | Workload | p50 | p95 |
| --- | --- | ---: | ---: |
| `target/release/examples/list --bench` | 100,000 generated rows, changing viewport, GPU wait | 1.613 ms | 2.154 ms |
| `target/release/examples/code --bench` | 100,000 lines, CPU insert and undo | 48.79 µs | 98.62 µs |
| `target/release/examples/workbench --bench` | Isometric viewport with docks, GPU wait | 3.370 ms | 3.914 ms |
| `target/release/examples/tracks` | 10,000 procedural GPU rectangles, GPU wait | 0.281 ms | 0.587 ms |

The last workload evaluates an immutable set of eased tracks in a shader. It sends 32 bytes of clock parameters per frame. No CSS, retained UI, input or text runs in that loop. Its individual p50s were 0.611, 0.281 and 0.273 ms. The [raw observations](application-runs.txt) include all runs.
