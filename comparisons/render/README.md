# Render experiments, phases 73–85

## 73. Architecture review

| Source | Observation | Canto experiment |
| --- | --- | --- |
| [Rasterizer](https://github.com/mindbrix/Rasterizer#performance) | Metal path geometry can be streamed using double buffering. Complex documents and tiny scenes have different winners. | Separate changed geometry from retained workloads. Compare uploaded instances before considering a native API. |
| [Vello](https://github.com/linebender/vello) | CPU path preparation plus GPU rasterization and the compute pipeline are distinct designs. | Keep fallback paths and measure repeated vector content separately from box tiles. |
| [Skia Graphite commands](https://github.com/google/skia/blob/main/src/gpu/graphite/DrawCommands.h) | Bind and draw operations are represented explicitly. | Track batches separately from upload cost. Never merge submissions across writes to a shared uniform without distinct storage. |
| [GPUI](https://zed.dev/blog/this-month-in-gpui-2026-11) | Compatible ordered primitives batch together. Simple shapes can avoid fragment work. | Preserve order and clip boundaries. Specialize SDF work for square corners. |

These are design references, not head-to-head measurements. The reference run in baseline.txt is examples/bench.rs on f90143f. No native backend fork is justified by that test.
