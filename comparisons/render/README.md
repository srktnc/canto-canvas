# Render experiments, phases 73–85

## 73. Architecture review

| Source | Observation | Canto experiment |
| --- | --- | --- |
| [Rasterizer](https://github.com/mindbrix/Rasterizer#performance) | Metal path geometry can be streamed using double buffering. Complex documents and tiny scenes have different winners. | Separate changed geometry from retained workloads. Compare uploaded instances before considering a native API. |
| [Vello](https://github.com/linebender/vello) | CPU path preparation plus GPU rasterization and the compute pipeline are distinct designs. | Keep fallback paths and measure repeated vector content separately from box tiles. |
| [Skia Graphite commands](https://github.com/google/skia/blob/main/src/gpu/graphite/DrawCommands.h) | Bind and draw operations are represented explicitly. | Track batches separately from upload cost. Never merge submissions across writes to a shared uniform without distinct storage. |
| [GPUI](https://zed.dev/blog/this-month-in-gpui-2026-11) | Compatible ordered primitives batch together. Simple shapes can avoid fragment work. | Preserve order and clip boundaries. Specialize SDF work for square corners. |

These are design references, not head-to-head measurements. The reference run in baseline.txt is examples/bench.rs on f90143f. No native backend fork is justified by that test.

## 74. Measurement protocol

Run `sh comparisons/render/run.sh 74` from the workspace, replacing 74 with the phase number. Read three consecutive blocks of six cases per file. Each case uses 20 warmups and 120 measured frames on a 1280×800 Metal target. Values are microseconds. CPU includes submission, total includes the completion fence. No presentation. The last frame supplies box counters only. Sparse moves the first and last of 1,000 boxes. Display replays 1,000 fills. Labels draws 180 text runs. Total percentiles cannot be subtracted from CPU percentiles to obtain GPU time.

The separate `profile --timestamps` probe returned only one valid pair on this machine (profile.txt). Do not report GPU-only timings. Background builds can affect these runs, especially p95. Treat the rows as regression probes, not isolated speedup claims.
