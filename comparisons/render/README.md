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

## Sharing CSS animation samples

Compared with 7e3b6ec, the [single-track implementation](shared.csv) reduced the median CPU clock update for 1,000 alternating tiles from 59.04 to 16.96 µs. Its [mixed workload](shared-frames.csv) still sampled the two CSS tracks separately. The next revision covers lists of local time-driven animations. It compares every track's phase before reusing the sample. Element-specific matrices, picking and event delivery remain independent. See [runtime semantics](../../docs/text-motion.md#drive-and-interrupt-keyframes).

Apple M4 Max, Metal, release builds, alternating process order, 20 warmups then 120 frames per case. The table compares 7e3b6ec and 318e075. Times are milliseconds, median of each run's p50 or p95. Fenced frames include CPU work and GPU completion without presentation. The frame tests use 1280 × 800 offscreen at 1×.

| Workload | Pairs | p50 before | p50 after | p95 before | p95 after |
| --- | ---: | ---: | ---: | ---: | ---: |
| [CPU clock only](multi.csv), 1,000 flat tiles | 6 | 0.0590 | 0.0169 | 0.0596 | 0.0178 |
| CPU clock only, 1,000 depth-sorted tiles | 6 | 0.0706 | 0.0260 | 0.0738 | 0.0289 |
| [Fenced](multi-frames.csv), 1,000 moving in opposite directions | 8 | 0.2733 | 0.2272 | 0.2847 | 0.2447 |
| Fenced, 1,000 moving and changing color | 8 | 0.2771 | 0.2270 | 0.2923 | 0.2452 |
| [Fenced UI keyframes](multi-pressure.csv), 10,000 visible boxes | 3 | 1.821 | 0.845 | 2.564 | 1.041 |
| Fenced UI keyframes, 100,000 visible boxes | 3 | 25.848 | 15.003 | 26.664 | 16.371 |

The last two cases animate color through ordinary Ui::draw_at. The separate precompiled 100,000-box GPU path stayed around 0.38 ms. The entire pressure process still peaked around 1 GB RSS. Construction, grouping after a restyle and first-frame costs fall outside these steady-state results.

With just two moving tiles the sharing threshold is never reached. The six-pair sweep's sparse p50 rose from 207.2 to 222.2 µs. The eight-pair traffic sweep showed 222.7 to 216.05 µs, with p95 rising from 233.7 to 247.95 µs. These runs differ in case order and CSS setup. The direction of the sparse p50 change is unresolved.

For each revision build `cargo build --release --locked --example animation_sweep --example render_sweep --example pressure` in a separate checkout. Copy the executables into target/sprint in the reporting checkout using the suffixes -clock, -render and -pressure respectively. Prefixes are independent (7e3b6ec), shared (9a76a62) and multi (318e075). Run from the reporting checkout after builds finish.

```sh
python3 comparisons/render/animation.py independent shared
python3 comparisons/render/clocks.py shared
python3 comparisons/render/animation.py independent multi
python3 comparisons/render/clocks.py multi
python3 comparisons/lead/pressure.py independent multi
```

## Memory and setup costs for repeated siblings

Release builds on one Apple M4 Max. All numbers in this table compare the initial and final binaries directly. The two processes alternate order each round. MB means 1,000,000 bytes. Peak RSS is the maximum resident set size for a whole process from macOS /usr/bin/time -l. It includes allocator and library costs and is not a sum of the rows.

| Operation or resource | Pairs | 92754c8 | 143ae3b |
| --- | ---: | ---: | ---: |
| Inline Rust Element size | — | 3,152 B | 704 B |
| [Responsive view](compact-memory.csv), peak RSS | 4 | 817.82 MB | 277.36 MB |
| Parse 100,000 boxes | 4 | 171.38 ms | 54.66 ms |
| First layout at 1,100 px | 4 | 208.22 ms | 72.47 ms |
| Change width to 1,280 px | 4 | 204.64 ms | 57.82 ms |
| [Pressure process](compact-pressure.csv), peak RSS | 3 | 1,018.05 MB | 352.65 MB |
| 100,000 UI color animations, p50 | 3 | 14.932 ms | 7.881 ms |
| 100,000 UI color animations, p95 | 3 | 18.252 ms | 8.481 ms |
| 10,000 UI color animations, p50 | 3 | 0.928 ms | 0.537 ms |

The responsive test alternates two CSS rule lists under the same parent. It verifies computed backgrounds at both widths and checks every box position and size after resize. Each size runs in a fresh process. The inline size excludes allocations reached by pointers. Labels with different text, inline styles, different parents and unique CSS rules should see less sharing. Resolution checks up to four previous preorder entries within the same pass. Dynamic values, interaction state, geometry and Taffy nodes stay independent.

The pressure process includes retained and animated scenes, precompiled GPU keyframes, CPU sampling and GPU completion. The table uses medians of the ordinary UI path's per-run percentiles after 20 warmups and 120 measured frames per case, offscreen at 1280 × 800. The [eight-pair traffic sweep](compact-frames.csv) records smaller scenes. For two moving ends among 1,000 boxes the median of p50 values dropped from 214.10 to 211.20 µs but p95 rose from 228.75 to 272.10 µs. This tail regression remains unresolved.

### Reproduction

Build `cargo build --release --locked --example style_memory --example render_sweep --example pressure` separately at each revision and copy the executables into target/sprint under the reporting checkout as PREFIX-memory, PREFIX-render and PREFIX-pressure. Run the comparisons serially after compilation. Prefixes and isolated results follow.

| Prefix | Revision | Change and evidence |
| --- | --- | --- |
| owned | 92754c8 | Initial implementation with the measurement example |
| peers | 937c9d9 | Resolved sibling style sharing, [responsive](peers-memory.csv) and [pressure](peers-pressure.csv) |
| reserved | 201498e | Preallocate UI and Taffy stores, [responsive](reserved-memory.csv) and [pressure](reserved-pressure.csv) |
| slots | 143ae3b | Shared animation names and exact slot reservation, [pressure](slots-pressure.csv) |
| compact | 143ae3b | Same final build for direct comparison against owned |

```sh
python3 comparisons/render/style_memory.py owned peers
python3 comparisons/lead/pressure.py owned peers
python3 comparisons/render/style_memory.py peers reserved
python3 comparisons/lead/pressure.py peers reserved
python3 comparisons/lead/pressure.py reserved slots
python3 comparisons/render/style_memory.py owned compact
python3 comparisons/render/clocks.py owned compact
python3 comparisons/lead/pressure.py owned compact
```

## Sparse updates in a retained batch

Eight alternating pairs of release builds on Apple M4 Max, Metal, 1,280 × 800 offscreen. Each scene has 1,000 boxes and uses 20 warmups followed by 120 forced frames. The sparse scene animates the first and last box. All entries below are medians across runs, in microseconds. The CPU timer ends immediately after submission. The wait measures wall time from there through device completion, including host scheduling. It cannot isolate GPU execution. Each percentile is computed from its own observations.

| Sparse scene | Rebuild | Retain and patch |
| --- | ---: | ---: |
| CPU p50 | 43.90 | 26.45 |
| CPU p95 | 52.15 | 34.25 |
| Wait p50 | 167.85 | 168.50 |
| Wait p95 | 187.20 | 187.35 |
| Complete frame p50 | 212.25 | 195.20 |
| Complete frame p95 | 232.50 | 216.50 |

Both versions wrote 16 instance bytes at the last sample. The new path skipped preparation of 998 static boxes and submitted one draw. The improvement was in CPU work. Keeping the sparse batch resident alongside a static and transient run increased the final GPU instance allocation in this sweep from 147,456 to 221,184 bytes. The usual idle buffer budget applies.

The [initial variant](patched-frames.csv) increased CPU p50 for dense movement from 56.90 to 73.85 µs. After inlining the shared box transformation, the [paired retest](inline-frames.csv) measured 56.70 and 55.55 µs respectively. Some cases remain variable. Opposite movement p95 rose from 246.75 to 249.10 µs, and paint-only p50 went from 214.00 to 216.55 µs.

Build `cargo build --release --locked --example render_sweep` separately at 389728d, 876b97e and d867789. Copy the executables to target/sprint/rebuild-render, target/sprint/patched-render and target/sprint/inline-render in the reporting checkout. Run these after compilation finishes.

```sh
python3 comparisons/render/clocks.py rebuild patched --phases
python3 comparisons/render/clocks.py rebuild inline --phases
cargo test --lib ui::tests::sparse -- --ignored --test-threads=1
```

## Multiple retained panels

Apple M4 Max, Metal, 1280 × 800, 100 rounded boxes per row. One UI traversal, no presentation. Each cell reports the median across eight runs, in microseconds. The initial and final binaries alternated order. Each case uses 20 warmups and 120 forced frames. CPU time includes submission, total includes the device completion wait. The [direct comparison](expanded-final-panels.csv) checks the submission and upload counters at the end of every case. A separate capture run checks 18 entire RGBA images for equality between builds and samples colors within each row.

| Panels | Submits before / after | CPU p50 before / after | Total p50 before / after | Total p95 before / after |
| --- | --- | --- | --- | --- |
| 1 static | 1 / 1 | 12.98 / 12.83 | 157.77 / 152.54 | 185.02 / 190.33 |
| 4 static | 4 / 1 | 48.48 / 14.35 | 198.48 / 138.63 | 211.58 / 144.60 |
| 8 static | 8 / 1 | 97.13 / 16.75 | 290.67 / 141.48 | 325.52 / 150.46 |
| 8 translating in alternating directions | 8 / 1 | 170.50 / 39.21 | 422.79 / 196.83 | 464.98 / 208.79 |
| 8 with one moving box each | 8 / 1 | 169.17 / 40.42 | 423.02 / 199.00 | 496.33 / 209.04 |
| 12 static | 12 / 1 | 304.15 / 19.06 | 553.60 / 145.73 | 699.35 / 152.96 |

[Combining passes](combined-panels.csv) kept the number of draws unchanged. It worked on adjacent cache hits, leaving the 12-panel case CPU-bound by repeated misses. [Raising the run limit](expanded-panels.csv) allowed this scene to keep 12 small buffers and avoid uploading 86,400 instance bytes per steady frame. The idle instance budget remains 16 MiB. Resident memory can increase within that budget. More than 32 runs or a smaller byte budget can still cause repeated eviction. Cold frames, interleaved vector work and single panels may see little benefit. The single-panel p95 rose by 5.31 µs in the direct comparison.

Build `cargo build --release --locked --example panel_sweep` in separate checkouts at 7de6767, 34224fc and 58c1f84. Copy the binaries into target/sprint in the reporting checkout as separate-panels, combined-panels and expanded-panels. Use the same expanded binary for expanded-final-panels. Run serially from the reporting root.

```sh
cp target/sprint/expanded-panels target/sprint/expanded-final-panels
python3 comparisons/render/panels.py separate combined
python3 comparisons/render/panels.py combined expanded
python3 comparisons/render/panels.py separate expanded-final
cargo test --lib paint::boxes -- --include-ignored --test-threads=1
```

## Text layout and selection

The [paired text sweep](converted-text.csv) compares a3e4c1d and 36876c6 on Apple M4 Max with Metal. Each case draws 160 labels at 1280 × 800. The timing includes submission and GPU completion without presentation. The editing case also changes one label and requests layout every frame. Each value is the median of six alternating run percentiles, with 20 warmups and 120 measured frames per run. Units are microseconds.

| Case | Before p50 | After p50 | Before p95 | After p95 |
| --- | ---: | ---: | ---: | ---: |
| ASCII labels | 548.65 | 515.85 | 623.98 | 640.25 |
| Ellipsis | 1092.33 | 598.27 | 1221.37 | 640.69 |
| Mixed emoji, Turkish and Hebrew | 1445.19 | 906.15 | 1587.56 | 969.79 |
| Wrapped, two lines | 1087.12 | 898.15 | 1192.56 | 989.08 |
| Editing | 497.83 | 468.65 | 551.92 | 515.50 |

The runner checks all pixels of frames 0 and 19 in a separate capture process and requires the edited frame to change. Equality with the baseline holds on this machine. Glyph coverage still depends on installed fonts. The ASCII p95 rose by 16.27 µs. These synthetic retained text panels do not cover immediate Canvas text or rich paragraphs.

The [selection comparison](final-selection.csv) checks the exact selected strings for 5,500 pointer sequences across five workloads. Timing covers a down, a move and a release on one line, excluding rendering and OS delivery. Each value is the median of eight p50 values after 100 warmups and 1,000 measured sequences per case.

| Case | Before µs | After µs |
| --- | ---: | ---: |
| Latin with combining mark | 6.167 | 0.250 |
| Bidirectional text | 4.583 | 0.208 |
| Emoji | 3.604 | 0.209 |
| Ellipsis | 3.396 | 0.209 |
| Uppercase and tab expansion | 6.146 | 0.250 |

Reproduce from separate release builds with `cargo build --release --locked --example text_sweep` and, starting at b41def6, `cargo build --release --locked --example selection_sweep`. Copy the binaries into target/sprint in the reporting checkout with the following names.

| Commit | Text executable | Selection executable |
| --- | --- | --- |
| a3e4c1d | measure-text | — |
| 52e3585 | placed-text | — |
| b41def6 | — | fresh-selection |
| 8b6cf1a | stops-text | stops-selection |
| 36876c6 | converted-text | converted-selection, also copied as final-selection |

Run the experiments serially. The intermediate runs record [positioned lines](placed-text.csv), [lazy character maps](stops-selection.csv), [their rendering cost](stops-text.csv) and [source transformation reuse](converted-selection.csv).

```sh
python3 comparisons/render/text.py measure placed
python3 comparisons/render/selection.py fresh stops
python3 comparisons/render/text.py measure stops
python3 comparisons/render/selection.py stops converted
python3 comparisons/render/selection.py fresh final
python3 comparisons/render/text.py measure converted
```

## Pointer hit testing

Apple M4 Max, release builds, CPU only. A regular grid of leaf buttons occupies part of a 1280 × 800 view. Inspection returns a preorder index. Click times include Ui::pointer down and up and check the returned button ID. A miss is a point in the empty part of the root. The benchmark verifies every result. It excludes layout, event listeners, frame updates, rendering, OS input delivery and presentation. Values below are medians of six alternating runs, in microseconds. Each case uses 16 warmups followed by 128 samples. Each run creates a new UI per size. The first query targets the first button and includes lazy index construction. The same first query time is repeated on all rows for that size.

| [Static grid](geometry-picking.csv) | Elements | Before p50 | After p50 | Before p95 | After p95 |
| --- | ---: | ---: | ---: | ---: | ---: |
| Inspect | 1,000 | 3.50 | 0.166 | 7.10 | 0.209 |
| Inspect | 10,000 | 35.98 | 0.250 | 69.10 | 0.375 |
| Inspect | 100,000 | 973.33 | 0.355 | 2174.33 | 0.563 |
| Click | 100,000 | 1834.44 | 0.625 | 4491.08 | 1.480 |
| Miss | 100,000 | 2643.50 | 0.041 | 2950.71 | 0.042 |

The first static query at 100,000 buttons took 1911 µs before and 1825 µs after. With [hover paint transitions](geometry-paint-picking.csv), the first query rose from 1935 µs to 4247 µs while repeated click p50 fell from 1511 µs to 0.563 µs. This variant advances the animation clock once before measuring input. It does not measure animating 100,000 buttons per event. The smallest grid of 32 buttons uses linear search. Sub-microsecond figures are sensitive to clock resolution and represent hot synthetic queries.

The index stores an ordered binary tree over blocks of eight consecutive siblings. At 100,000 leaves its bounds array occupies 512 KiB, excluding collection overhead. Overlap and exceptional transforms can cause many branches to be visited. Dense motion, nested descendants and depth sorting can require a full scan. The [first implementation](tree-picking.csv) excluded groups with many active leaves, including color-only changes. The final version checks whether these styles can move the hit bounds.

Build `cargo build --release --locked --example picking_sweep` in separate checkouts for 306f4f1, 786b8d7, 794e86d and 7993ca1. Copy the binaries into target/sprint in the reporting checkout as linear-pick, tree-pick, allactive-pick and geometry-pick respectively. Run serially after building.

```sh
python3 comparisons/render/picking.py linear tree
python3 comparisons/render/picking.py allactive geometry --paint
python3 comparisons/render/picking.py linear geometry
cargo test --lib ui::picking
```

## Scrolling retained lists

Apple M4 Max, Metal, 640 × 480 offscreen at 1×. Every row stays in the UI tree. A 360 px high viewport shows about 15 rows of 24 px each, advancing by 13 px per sample. The [direct comparison](rows-scroll.csv) alternates six pairs of release processes with 10 warmups and 60 measured frames per case. All values are medians of per-run percentiles in microseconds. Input includes Ui::scroll and its pointer update. CPU includes input, animation sampling, drawing and submission. Total adds the GPU completion wait. Startup, initial layout and display presentation are excluded.

| Scene | Input p50 before / after | CPU p50 before / after | Total p50 before / after | Total p95 before / after |
| --- | ---: | ---: | ---: | ---: |
| 100 boxes | 1.75 / 0.58 | 98.54 / 65.21 | 364.31 / 309.17 | 439.52 / 390.60 |
| 1,000 boxes | 13.19 / 0.61 | 373.65 / 62.83 | 560.48 / 234.06 | 637.29 / 322.90 |
| 10,000 boxes | 129.33 / 0.65 | 3132.40 / 64.98 | 3696.33 / 345.54 | 3958.19 / 653.90 |
| 1,000 text labels | 13.79 / 0.65 | 499.10 / 164.90 | 806.38 / 460.19 | 1066.96 / 709.42 |

[Visible range selection](culled-scroll.csv) cut draw preparation but still updated every row matrix. Its 100-box p95 rose from 447 to 616 µs in that run. [Resolving the translation on demand](lazy-scroll.csv) removed most of the remaining scroll cost. The direct comparison above reruns the original and final implementations. Each run verifies the row under the pointer after every frame. A separate capture process compares all RGBA bytes for frames 0, 9 and 69 in all four cases. Additional GPU tests compare fractional offsets at 1× and 2× with the unculled path.

Build `cargo build --release --locked --example scroll_sweep` in separate checkouts at c755622, b7cbf74 and 889e4f7. Copy each executable into target/sprint under the reporting checkout as all-scroll, culled-scroll and lazy-scroll respectively. Run serially.

```sh
cp target/sprint/lazy-scroll target/sprint/rows-scroll
python3 comparisons/render/scroll.py all culled
python3 comparisons/render/scroll.py culled lazy
python3 comparisons/render/scroll.py all rows
cargo test --lib ui::rows -- --include-ignored --test-threads=1
```

## GLFW scene nodes

The [viewport probe](viewport.csv) compares 1852c23 and e0e0c6f using the same two-instance assembly, eight faces in total. Before the timed runs, the script checks complete RGBA equality at frame 19 of the stationary and orbit cases with no edits. Each test runs on a 960 × 540 Metal texture without presentation or HUD. The pass loads the prior color target and clears depth. Eight alternating pairs on one Apple M4 Max, release builds, 20 warmups then 120 samples. All values are medians across runs in microseconds.

| Camera | CPU p50 before / after | Fenced p50 before / after | Fenced p95 before / after |
| --- | ---: | ---: | ---: |
| Static | 41.67 / 18.02 | 223.42 / 169.81 | 322.17 / 217.52 |
| Orbit | 41.54 / 35.85 | 220.08 / 209.42 | 260.08 / 254.58 |

The new vertex stream adds a four-byte node index per vertex. One storage buffer holds 144 bytes per node. The renderer sends the span from the first to the last changed record in one write and skips unchanged data. The original renderer sent three uniform updates every frame. This tiny fixture measures submission overhead. Large scenes, input latency and picking throughput are outside its scope.

At each revision run `cargo test --manifest-path integrations/glfw/Cargo.toml --release --locked --no-run`. Copy the reported test executable to target/sprint/baked-view and target/sprint/nodes-view respectively in the reporting checkout. Run `python3 comparisons/render/viewport.py` from there. Run `cargo test --manifest-path integrations/glfw/Cargo.toml --release --locked -- --include-ignored --test-threads=1` for the hierarchy, GPU and selection cases.

## GLFW materials

Eight alternating process pairs on Apple M4 Max, Metal, 960 × 540. Release builds use 20 warmups and 120 frames per camera mode. Values below are medians of run percentiles in microseconds including GPU completion. Import, image decoding, uploads at construction, HUD and presentation are excluded.

| Scene | Camera | p50 before / after | p95 before / after |
| --- | --- | ---: | ---: |
| [Assembly without materials](fallback.csv) | Static | 177.77 / 170.73 | 238.29 / 210.29 |
| Assembly without materials | Orbit | 213.69 / 214.94 | 239.46 / 235.50 |
| [Swatches](swatches.csv) | Static | 183.02 / 176.71 | 225.67 / 213.15 |
| Swatches | Orbit | 210.75 / 216.90 | 237.90 / 255.69 |

The assembly comparison checks complete RGBA equality at frame 19 in both cases before timing. Swatches compares one mesh rendered with the original height tint against the same geometry with two material runs, a 32 × 32 texture and a solid color. That comparison expects different images. A separate GPU test checks all four quadrants, solid shading and picking across runs. These small scenes do not predict performance on large textured models.

Build the release GLFW test executables as in [the node test](#glfw-scene-nodes), using e0e0c6f for nodes-view and the current checkout for materials-view. Run `python3 comparisons/render/viewport.py fallback` and `python3 comparisons/render/viewport.py swatches` separately.

## GLFW mip filtering

The [direct comparison](hybrid-filtering.csv) uses the same two panels with one shared 32 × 32 image in both builds. The baseline samples level zero on both panels. The final build honors the right panel's trilinear request. The left panel stays at level zero. In each of the two captured camera views all 5,625 samples in the left interior matched. The right interior changed at all 5,625 points. This checks filter isolation without treating different pixel values as a quality score.

Eight alternating pairs of release processes on Apple M4 Max, Metal at 960 × 540. Setup measures viewer construction, resource upload and a completion fence after parsing, once per process. Each camera mode uses 20 warmups and 120 timed frames, with GPU completion but no HUD or presentation. Times are medians of per-run observations in microseconds. The fixture tests one small image. It does not establish the best crossover size on other hardware.

| Measurement | Base level | Final |
| --- | ---: | ---: |
| Setup | 893.58 | 1038.90 |
| Static p50 | 179.40 | 183.27 |
| Static p95 | 232.48 | 232.15 |
| Orbit p50 | 217.46 | 215.44 |
| Orbit p95 | 263.60 | 251.04 |

The [first GPU implementation](filtering.csv) added a pipeline for this image. The [second paired test](fastmips-filtering.csv) compared that implementation to a small-image CPU path. Setup fell from 14.08 to 0.99 ms. The maximum sampled channel difference was one out of 255 in both frames. Orbit p95 in this separate pair rose from 249.17 to 261.42 µs. For the example texture six levels require 5,460 RGBA bytes compared with 4,096 bytes at level zero, excluding backend alignment.

Build `cargo test --manifest-path integrations/glfw/Cargo.toml --release --locked --no-run` at 72e2b63, ca4ae8e and 29cb724. Copy the reported test executables into target/sprint under the reporting checkout as baselevel-view, pyramid-view and fastmips-view respectively. Run in sequence.

```sh
cp target/sprint/fastmips-view target/sprint/hybrid-view
python3 comparisons/render/filtering.py
python3 comparisons/render/filtering.py pyramid fastmips
python3 comparisons/render/filtering.py baselevel hybrid
```

## GLFW transparency

Apple M4 Max, Metal, release builds. Eight alternating pairs at 960 × 540 with 20 warmups and 120 forced frames per case. Times below are medians of per-run percentiles in microseconds, including GPU completion. They exclude asset loading, the HUD, presentation and picking. The [transparency fixture](alpha.csv) explicitly clears its color target each frame. The old renderer treated all five panes as solid. The new one renders their different alpha modes and stores a visible triangle ID alongside color. This changes the expected result. The [opaque control](opaque.csv) uses the separate two-panel swatch fixture and requires byte-identical images at frame 19.

| Scene | Camera | p50 before / after | p95 before / after |
| --- | --- | ---: | ---: |
| Transparent | Static | 189.63 / 218.81 | 246.33 / 251.90 |
| Transparent | Orbit | 242.35 / 242.52 | 296.12 / 317.25 |
| Opaque | Static | 156.79 / 157.06 | 194.42 / 195.58 |
| Opaque | Orbit | 209.42 / 211.08 | 244.77 / 276.96 |

The additional ID attachment consumes about 1.98 MiB at this size. The [click probe](alpha-click.csv) times Viewer::press on an already completed transparency frame, including the synchronous four-byte readback. Eight runs with 20 warmups and 120 measured presses gave median p50 125.69 µs and p95 213.08 µs. A busy GPU can increase this wait.

Build the GLFW release test executables at 736ccc0 and f3eed5c as described in the node test. Copy them to target/sprint/solid-view and target/sprint/alpha-view. Run `python3 comparisons/render/viewport.py alpha` and `python3 comparisons/render/viewport.py opaque`. For the click probe run `cargo test --manifest-path integrations/glfw/Cargo.toml --release --locked coverage_click_cost -- --ignored --nocapture` eight times on the current checkout. The separate coverage test verifies both camera directions, edited transforms, mask holes, zero alpha, depth, selection highlights and a resized framebuffer.

## GLFW surface shading

The [six-sphere test](finishes.csv) uses the same 13,248 triangles in both builds. The earlier viewer uses flat shading. The new viewer imports smooth normals and evaluates metallic-roughness materials, a tangent-space normal map and a packed metallic-roughness texture. Color output changes intentionally. A GPU test varies one material at a time and checks that only the corresponding sphere changes. The [simple swatch control](swatch-control.csv) requires identical captured pixels across builds.

Apple M4 Max, Metal, release builds, 960 × 540 without presentation or HUD. Values in microseconds are medians of eight alternating process pairs after 20 warmups and 120 samples per camera mode. Fenced times include CPU encoding, queue submission and GPU completion. Asset parsing, image decoding and pipeline creation are excluded.

| Scene | Camera | Fenced p50 before / after | Fenced p95 before / after |
| --- | --- | ---: | ---: |
| Six spheres | Static | 244.29 / 331.94 | 350.31 / 462.52 |
| Six spheres | Orbit | 299.90 / 361.73 | 495.83 / 500.06 |
| Simple swatches | Static | 151.83 / 157.17 | 267.58 / 243.38 |
| Simple swatches | Orbit | 204.67 / 211.08 | 380.69 / 340.21 |

The material attribute stream uses 40 bytes per vertex instead of eight, and the per-node GPU record grows from 144 to 224 bytes. The [conditional sampling experiment](skip-missing.csv) skipped the packed texture lookup for plain factors. Its orbit median increased from 336.02 to 379.67 µs. The final renderer restores the previous uniform sampling path.

Build the release test executables as described under GLFW scene nodes at c2eef7e, 9bd66d6 and fa74dfa. Copy them to target/sprint/flat-view, target/sprint/pbr-view and target/sprint/pbrfast-view. Run `python3 comparisons/render/viewport.py finishes`, then repeat with `swatch-control` and `skip-missing`. To reproduce the front-facing PNG, set CANTO_FINISHES_PREVIEW to an absolute new path and run the ignored finishes_preview test.

## GLFW skeletal animation

The [rest-pose comparison](rig.csv) uses the same Reed GLB in 992187d and 4c93d9a. The original renderer ignores skin data. The second renderer uses the GPU joint palette and visible triangle IDs. The two camera captures at frame 19 matched byte for byte. The [playback comparison](playback.csv) uses 4c93d9a on both sides, advancing the clip by 1/60 second per frame only in the playing variant. Captures must differ. GPU tests separately verify picks against the moving silhouette, joint manipulation and reset, clip changes and seeking.

Apple M4 Max, Metal, release builds, 960 × 540 offscreen. Eight alternating pairs with 20 warmups and 120 forced frames each. Values are medians across run percentiles in microseconds including the completion wait. The test clears color and depth, excludes HUD and presentation, and loads the GLB before timing.

| Comparison | Camera | CPU p50 | Fenced p50 | Fenced p95 |
| --- | --- | ---: | ---: | ---: |
| Rigid / skinned | Static | 27.50 / 29.08 | 309.50 / 201.17 | 346.19 / 404.04 |
| Rigid / skinned | Orbit | 45.65 / 46.77 | 250.21 / 254.44 | 265.38 / 272.79 |
| Paused / playing | Static | 28.83 / 47.94 | 218.75 / 260.65 | 403.46 / 444.96 |
| Paused / playing | Orbit | 47.38 / 49.38 | 254.15 / 253.29 | 282.83 / 279.44 |

The fixed-camera times varied widely and the silhouette changes during playback. These measurements do not establish a general speedup. The fixture has three joints, writing 192 bytes per changed palette. It does not represent a crowd or a large rig.

Build the release test executables as in the GLFW scene nodes section, using the two revisions above. Copy them to target/sprint/rigid-view and target/sprint/skinned-view. Run `python3 comparisons/render/viewport.py rig` and `python3 comparisons/render/viewport.py playback`.

## Clip transitions

The [CPU test](fade-clips.csv) alternates instant cuts and 350 ms crossfades
in the same release executable on Apple M4 Max. Each of eight processes
runs both cases in alternating order. Each case advances the three-joint Reed
fixture at 60 simulated steps per second, switching clips every 30 frames.
It discards 20 batches and times 100 batches of 300 frames. Values are
medians of batch percentiles divided by 300. They cover local sampling,
parent transforms, manual offsets and palette construction. They exclude
uploads and drawing.

| Transition | Batch p50 ns/frame | Batch p95 ns/frame |
| --- | ---: | ---: |
| Cut | 179.10 | 191.60 |
| Crossfade | 240.63 | 254.24 |

[Skipping identical rotations](steady-clips.csv) measured 240.70 ns/frame
at p50 during crossfades. Its [fenced measurements](steady-joints.csv) varied
by camera mode. The experiment was reverted.

The [GPU comparison](transition.csv) uses the same switches and expects
different images during the transition. The [continuous playback control](continuous.csv)
expects identical captures with no switches. Both use eight alternating pairs
on Metal at 960 × 540 with 20 warmups and 120 forced frames per camera mode.
Fenced p50 for a stationary camera went from 414.79 to 353.02 µs with switches
and from 351.42 to 415.77 µs without switches. The variability exceeds the
isolated CPU difference. No overall frame-time improvement is established.

Build the GLFW release tests at 2b746da, eddccf6 and 91608e8 and copy the
executables to target/sprint/cut-view, fade-view and steady-view. Run from the
reporting checkout after all builds finish.

```sh
python3 comparisons/render/clips.py fade
python3 comparisons/render/clips.py steady
python3 comparisons/render/viewport.py transition
python3 comparisons/render/viewport.py continuous
python3 comparisons/render/viewport.py steady-joints
```

## GLFW morph targets

Bloom uses two instances of an indexed mesh with two morph targets apiece.
One instance is also skinned. Each moves at a fixed 60 simulated steps per
second. Release builds on Apple M4 Max, Metal at 960 × 540, eight alternating
process pairs with 20 warmups and 120 forced frames. The table reports the
median of each run percentile in microseconds, including submission and GPU
completion without presentation, HUD, loading or construction.

| Experiment | Camera | p50 before / after | p95 before / after |
| --- | --- | ---: | ---: |
| [Add morphs](bloom.csv) | Static | 261.29 / 263.90 | 440.13 / 441.48 |
| Add morphs | Orbit | 251.44 / 257.19 | 335.15 / 328.21 |
| [Index via storage buffer](morph-index.csv) | Static | 284.06 / 315.31 | 450.56 / 525.50 |
| Index via storage buffer | Orbit | 258.56 / 308.19 | 406.98 / 450.63 |
| [Pack index into vertex](morph-packed.csv) | Static | 285.29 / 273.35 | 447.04 / 454.25 |
| Pack index into vertex | Orbit | 254.60 / 252.12 | 345.56 / 363.44 |

The first test expects a visible change. The [Reed control](morph-control.csv)
requires unchanged images without morph targets. Both indexing comparisons
use the original expanded morph implementation as their baseline and
require identical GPU captures at frame 19 for both camera modes. The last
variant trades a small increase in p95 for lower memory use. A separate
GPU test checks that picks follow the silhouette after changing weights.

The expanded implementation stores 46,080 deltas at 48 bytes plus four
12-byte records, totaling 2,211,888 bytes. The final variant stores 7,776
deltas, 23,040 four-byte indices and four eight-byte records for 465,440
bytes. This calculation covers the extra GPU buffer payload for morphing,
excluding backend alignment, skin data and other geometry.

Build the release GLFW test executables at c180e91, 1d1cee5, 6a8245e and
1020e8a and copy them to target/sprint/unmorphed-view, morphed-view,
indexed-view and packed-view respectively. Run `python3 comparisons/render/viewport.py bloom`
from the reporting checkout and repeat with `morph-control`, `morph-index`
and `morph-packed`.

## Animated PNG export

Release builds on Apple M4 Max, Metal, 640 × 360. Six alternating pairs of
fresh command-line processes. Wall time includes startup, loading, rendering,
GPU readback, encoding and file output. The runner decodes every frame with
Pillow after timing and compares composited RGBA, count, loop and delay.
The [raw results](export.csv) cover 936 paired frame comparisons.

| Source | Frames | Full bytes | Changed rectangle bytes | Full wall ms | Changed rectangle wall ms |
| --- | ---: | ---: | ---: | ---: | ---: |
| CSS marker | 60 at 30 fps | 1,119,948 | 59,069 | 186.94 | 186.69 |
| Bloom clip 1 | 96 at 24 fps | 3,696,240 | 3,334,999 | 292.53 | 267.56 |

The marker's small changed area explains the size reduction. Its wall time
was effectively unchanged. Dense motion can cover the entire frame and the
encoder retains an extra RGBA frame for comparison. This is an offline export
test, not a playback or presentation rate.

At c21c529 and 38ddb7e build the release canto binary and the release GLFW
integration. Copy each pair to target/sprint under the reporting checkout as
full-animate, full-3d and delta-animate, delta-3d respectively. Run
`python3 comparisons/render/export.py` with no other builds in progress.
