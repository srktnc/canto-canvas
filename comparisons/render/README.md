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

## Reading the measurements

Phases 75–78 use the same sweep as 74, with a final check at 85. The phase 74 run overlapped other builds. Use the paired run below for the overall comparison. Phase 75 moves code and does not itself claim a speedup. Phase 76 changes the sparse workload from 1,000 uploaded instances to 2 (72,000 to 144 bytes), without reducing dense uploads. Phase 77 takes display-list fills from the vector path to one instanced box draw. Phase 78 initially avoided computing radial distances on straight edges and reuses the outer distance for concentric inset strokes. Neither the timings nor the edge antialiasing are guaranteed identical across backends.

For the following examples run `cargo run --release --locked --example NAME` three times. Each reported value is a median of three p50 values, never a comparison between unrelated scenes.

| Phase | NAME and matching files | Workload | Before | After |
| --- | --- | --- | ---: | ---: |
| 79 | layers_bench, layers78–79 | Cached graph traversal, CPU µs | 0.557 | 0.073 |
| 80 | layers_bench, layers79–80 | Cached traversal after visibility pruning, CPU µs | 0.073 | 0.044 |
| 81 | layers_bench, layers80–81 | One changed tile, synchronized µs | 353.750 | 192.708 |
| 82 | atlas_bench, atlas81–82 | 512 system color glyphs, ms | 1.104 | 0.330 |
| 83 | atlas_bench, vector83 | 512 sprites, separate vs batched, ms | 0.876 | 0.188 |
| 83 | atlas_bench, vector83 | 512 circles, vector vs SDF, ms | 1.089 | 0.142 |
| 84 | tracks, tracks83–84 | 10,000 GPU tracks, ms | 0.318 | 0.242 |
| 85 | [bench-alpha](../../tools/bench-alpha.rs), alpha85 | 4K RGBA conversion, scalar vs automatic, ms | 3.5706 | 0.3652 |

The layer workload uses 256 unrelated nodes and 128 layers of which 64 are visible. Removing offscreen work did not measurably improve the synchronized tile median in phase 80. Partial damage in 81 did. The atlas files also report cold sheet construction for unique and repeated SVGs. See [the rendering guide](../../docs/rendering.md) for the isolated conversion command. This excludes decode, source restoration and upload. The benchmark compares output bytes before timing.

## Alternating comparison

Run `git worktree add --detach /tmp/canto-compare 3f4a8ae` and `sh comparisons/render/paired.sh /tmp/canto-compare` from the final checkout. Remove that test checkout with `git worktree remove /tmp/canto-compare` afterward. Both binaries are built first. Six rounds alternate execution order between the pre-extraction code and phase 85. [Raw measurements](paired.csv) include the mixed header + 1,000 tiles from bench (paused/running). Each column is a median of the corresponding six run percentiles, in microseconds, including GPU completion.

The first comparison ([branch variant](paired-branch.csv)) showed a higher median on rounded boxes. The final shader restores branchless outer distance evaluation while retaining the concentric stroke optimization. This is a second complete run. Run `python3 comparisons/render/summarize.py comparisons/render/paired.csv` to rebuild the table.

| Case | Before p50 | After p50 | Before p95 | After p95 |
| --- | ---: | ---: | ---: | ---: |
| square | 163.10 | 168.50 | 256.25 | 260.10 |
| rounded | 152.40 | 150.55 | 166.60 | 167.25 |
| sparse | 216.60 | 221.70 | 243.50 | 269.15 |
| moving | 281.25 | 282.50 | 312.25 | 331.60 |
| display | 1786.55 | 162.75 | 2091.10 | 187.95 |
| labels | 627.75 | 575.05 | 696.80 | 625.40 |
| tracks | 247.50 | 232.00 | 546.50 | 391.00 |
| (paused) | 386.50 | 360.00 | 472.00 | 414.00 |
| (running) | 255.50 | 257.50 | 299.00 | 319.50 |

The large display-list win applies to contiguous eligible fills. The mixed running scene was essentially unchanged at p50 and slower at p95. Square and sparse p50 rose by 3.3% and 2.4% respectively. Less bandwidth did not translate into lower latency for two small writes. These measurements do not establish a general frame-time improvement. Individual runs can vary with power state, and later workloads can be affected by earlier ones. The original isolated bench output in final.txt predates the branch rollback.

## Animation updates after the backend comparison

The CPU clock test calls `Ui::advance_animations` with 1,000 tiles and includes playback, lifecycle event handling, transforms and depth order. The separate render test uses `render_sweep` with 1,000 moving boxes and includes GPU completion. Its boxes move together on individual two-second animations, whereas the clock test alternates direction every other tile over one second. These are separate workloads. All times below are microseconds on Apple M4 Max, median of six p50 values in alternating execution order with 20 warmups and 120 samples per run. Each row has its own paired baseline.

| Change | Measured operation | Before | After |
| --- | --- | ---: | ---: |
| [Sibling ordering](depth.csv) | All children animate in depth | 2504.73 | 77.48 |
| Sibling ordering | Every other child animates in depth | 1287.50 | 40.85 |
| Sibling ordering | Flat translation clock | 62.96 | 63.56 |
| [Clock division](timing.csv) | Flat translation clock | 63.56 | 59.08 |
| Clock division | Moving boxes including GPU wait | 271.75 | 268.45 |
| [Translation matrix](translation.csv) | Flat translation clock | 59.35 | 59.23 |
| Translation matrix | Moving boxes including GPU wait | 267.40 | 262.25 |

Repeated sibling sorting dominated the depth workload. Adjacent dirty subtrees with the same parent can share its ordering after all animations are sampled. Other parents and child subtrees still receive their own sorts. The depth improvement applies to that CPU path. Small differences in synchronized timings are within plausible run-to-run variation. For example the last flat clock p95 rose from 59.83 to 61.23 µs. No cross-engine ranking follows from these paired tests.

For each revision build `cargo build --release --locked --example animation_sweep --example render_sweep` in a detached checkout. Copy both executables into the reporting checkout at `target/sprint/NAME-clock` and `target/sprint/NAME-render` respectively. Use before (8c6b0d0), depth (2097e3b), timing (944b065) and translation (fb96d34). Run these commands from the repository root after all builds finish. Each invocation replaces the second name's CSV.

```sh
python3 comparisons/render/animation.py before depth
python3 comparisons/render/animation.py depth timing
python3 comparisons/render/animation.py timing translation
```

## Box upload traffic

The [first split](traffic.csv) reduced position traffic but raised the mixed workload p50 from 260.65 to 277.30 µs. It used two GPU writes for full updates. The [second comparison](joined.csv) pairs the original implementation with a single staging allocation for adjacent full streams. The table uses the second comparison only.

| 1,000 boxes | Instance bytes before / after | CPU p50 µs before / after | Fenced p50 µs before / after | Fenced p95 µs before / after |
| --- | ---: | ---: | ---: | ---: |
| Retained | 0 / 0 | 12.90 / 12.65 | 167.05 / 167.15 | 226.65 / 227.05 |
| Two moving ends | 144 / 16 | 52.55 / 51.40 | 208.65 / 207.10 | 221.50 / 220.45 |
| Moving together | 72000 / 8000 | 107.10 / 103.35 | 257.95 / 258.15 | 278.35 / 269.30 |
| Opposite directions | 72000 / 8000 | 106.90 / 103.35 | 257.35 / 257.70 | 272.60 / 268.35 |
| Color only | 72000 / 64000 | 95.10 / 94.30 | 245.35 / 244.50 | 258.15 / 257.30 |
| Motion and color | 72000 / 72000 | 110.95 / 111.35 | 263.20 / 261.65 | 279.35 / 274.60 |

Apple M4 Max, Metal, 1280 × 800, 20 warmups and 120 forced frames per case, eight alternating pairs. Each timing is the median of eight run percentiles. CPU includes submission and fenced time includes completion. Bytes are the last measured frame's instance writes, excluding uniforms. Moving together still samples individual CSS animations. For a parent-only translation the existing retained group path avoids instance writes entirely. The large reduction in position traffic did not produce a comparable frame-time change. Nine RHI probe captures (frames 0, 13 and 19 for three workloads) matched the original RGBA bytes on this device.

Build `cargo build --release --locked --example render_sweep --example rhi_probe` separately at c2c8ae1, 1ba66c2 and 81c125f. Copy the render_sweep binaries into the reporting checkout under target/sprint as interleaved, streams and joined respectively. From the reporting root run `python3 comparisons/render/traffic.py` and `python3 comparisons/render/traffic.py joined`. The scripts check all six cases, draw counts and transferred bytes before writing the CSVs. To compare pixels, run each rhi_probe with argument metal and save target/sprint/wgpu-*.rgba before launching the next binary.
