# Engine integration guide

The development branch targets interactive editors and host-owned render loops. Start with [embedding](embedding.md) for texture requirements or [the three desktop hosts](../integrations/README.md) for native examples.

| Task | Run from the repository root |
| --- | --- |
| Submit a host texture to a worker | `cargo run --example threaded` |
| Composite over an existing scene | `cargo run --example host` |
| Render without initializing a GPU | `cargo run --example software -- target/button.png` |
| Decode local video to a reusable texture | `cargo run --example video -- path/to/clip.mp4` |
| Arrange a workspace | `cargo run --example workbench` |
| Connect and preview material nodes | `cargo run --features desktop --bin canto-studio -- --graph` |
| Exercise large scenes | `cargo run --release --example scale` |

## Frame ownership

[RenderWorker](../crates/platform/canto-window/src/worker.rs) creates the scene on a native thread, so non-Send UI state can stay there. Only the requests and replies cross threads. One waiting frame is allowed behind a running frame. On a full queue the host receives its unsent frame back. Keep pointer press and release events in order when coalescing movement. A reply indicates CPU completion. Use the host queue's synchronization when GPU completion matters. Dropping the worker waits for accepted jobs, so avoid a render callback that waits for the dropping thread. The built-in window loop still uses direct rendering by default.

When a text update keeps the viewport and container styles stable, layout reuses the tree and refreshes changed transform subtrees. Container-dependent styles still use the full resolve path. Geometry changes can propagate to siblings.

## Diagnostics and desktop tools

In the main demo press **F1** for computed styles and bounds. **F2** switches to render counters and the last input category. **F3** writes JSON to stdout with up to 60 frame samples and 60 recent input categories. Draw counts cover instanced boxes. CPU time omits the inspector, GPU execution and presentation. Use the separate profiling example for GPU counters.

With the desktop feature, capture `WindowPlacement` in `Scene::closing` and use `restore` in `mounted`. The host controls persistence. Positions are relative to monitor origins and clamped to the available display bounds. Compositors may ignore positioning.

[Video](../crates/graphics/canto-shader/src/video.rs) requires FFmpeg on PATH and a trusted local file. Each blocking call reads one scaled RGBA frame. The sample decodes up to 120 frames without audio. A player must supply timing and schedule decoding away from UI input.

## CPU and foreign hosts

`Ui::software_png` draws through tiny-skia with Rustybuzz shaping of bundled Inter. The CPU path supports filled rounded rectangles, uniform borders, affine transforms and single-line text. It approximates inherited opacity per primitive and uses fixed text metrics. Advanced typography, gradients, clipping, pictures and custom canvas callbacks require the GPU path. The main crate still links graphics dependencies. [Foreign-language clients](../bindings/README.md) can request layout and CPU previews without a window.

## Measurements

[Three matched comparison runs](../comparisons/engine/summary.csv) used Apple M4 Max, Metal, 1280 × 800 RGBA8, 20 warmups and 120 forced frames per case. Values below are medians of run medians in milliseconds. The [benchmark methods](../comparisons/README.md) explain presentation and timing limits.

| 1,000 tiles | Canto batched | egui | Qt Quick |
| --- | ---: | ---: | ---: |
| Static | 0.223 | 1.141 | 0.205 |
| Moving group | 0.290 | 1.091 | 0.207 |
| Moving tiles | 0.476 | 1.108 | 1.118 |

Run `python3 comparisons/report.py comparisons/engine` to recompute the table from the six raw CSV files. The [separate scale workload](../comparisons/engine/scale.csv) uses smaller geometry to keep every element visible. Its million-row operation measures range lookup only. The 100,000-row rendered scrolling list measured 1.416 ms p50 and 1.684 ms p95 in one run.
