# Release probes

Baseline binaries from 41b376c, Apple M4 Max, Metal, rustc 1.100.1. Build with
`cargo build --release --locked -p canto-canvas --example render_sweep --example dynamic_bench --example style_sweep --example document_bench`
and run `python3 comparisons/qualification/sample.py target/release/examples LABEL` on macOS.
Each of three rounds starts a fresh process per probe. Peak RSS repeats across
cases in a process. Do not sum it or interpret it as VRAM. Render and editor
frames include a completion fence. Other cases are CPU only. Use interleaved
pairs for change attribution.

## Window presentation

Run `cargo run -p canto-canvas --locked --release --example present_probe`.
The [default](native.csv) injects a button action after surface acquisition.
Use `-- --live` to time the first native event delivered to the scene for each
update during 15 seconds. The [fenced run](fenced.csv) adds `-- --fence` to wait
for completion before present. It deliberately changes scheduling. After 20
warmups, median/p95 injection to queue return were 293/395 µs without a fence
and 1104/2016 µs with it. Neither measures physical input or monitor scanout.
CPU includes submission. Fence time includes host scheduling. The isolated
box probe (`--features profiling --example profile -- --timestamps`) returned
79 valid pairs out of 120 on Metal, insufficient for GPU percentiles.

## Editor resource cycling

Run `cargo build --release --locked -p canto-canvas --features profiling --example editor_soak`
and `/usr/bin/time -l target/release/examples/editor_soak 60`. In the
[60-cycle sample](soak.csv) four 10,000-line editors scroll and edit together
for 120 frames, then two empty frames allow recycling. The process reached
85,884,928 bytes peak RSS. After each drop the backend reported 8 buffers
and 2 textures. Known editor RGBA8 storage totals 3,932,160 bytes while
active. This excludes driver allocations and other textures. Rust allocator
calls include all threads and default reallocations. These counters do not
estimate total VRAM or rule out long-term leaks.

## Paired interaction results

Build `interaction_bench` in release mode and save each executable. Run
`python3 comparisons/qualification/pair.py BEFORE AFTER LABEL CASE...`.
Eight process pairs alternate order. Each case drops 20 warmups and measures
120 frames. Times below are medians of process percentiles in µs.
Mixed paint uses 120 background fills followed by 120 labels. The fixed
custom face is a separately registered copy of DM Serif. Scrolling uses
960 × 720 at 1× and moves exactly 24 logical pixels per frame. Selector
cases are CPU only. Concurrent builds can affect absolute timings.

| Change | p50 before → after | p95 before → after |
| --- | ---: | ---: |
| [Mixed paint](labels.csv) | 490.10 → 332.27 | 617.54 → 452.62 |
| [Fixed custom font](labels.csv) | 464.77 → 315.58 | 607.15 → 378.85 |
| [Aligned editor scroll](scrolling.csv) | 960.29 → 437.31 | 1256.63 → 790.19 |
| [Row with :has](selectors.csv) | 251.13 → 120.25 | 308.27 → 135.65 |
| [Adjacent sibling](selectors.csv) | 119.33 → 2.04 | 132.00 → 2.40 |
| [Focus-visible](selectors.csv) | 187.73 → 104.50 | 208.00 → 115.46 |

The [initial scroll control](rows.csv) used the same canvas as the custom
font case. That disables retained surfaces, so it tests the fallback. The
second comparison isolates the editor on a fresh canvas in both executables.
Partial rows still invalidate on scroll. Complex relational selectors can
still scan the entire tree.

[Combined samples](combined.csv) follow phases 182–185. Separate paired
rechecks against 41b376c found no general speedup. In particular,
[static display](../replay/q186.csv) p95 rose from 156.45 to 170.60 µs,
plain labels p50 rose from 358.75 to 363.95 µs, [editing](../dynamic/q186.csv)
p50 moved from 255.54 to 252.67 µs and
[100k-line middle edits](../dynamic/storage/q186.csv) from 542 to 605 ns.
These are separate runs of a moving development branch and cannot attribute
small changes to a specific patch. Both reference application screenshots
passed at the existing channel tolerance.

A separate scaled edit test exposed a difference of 54 color channels
after changing from 1× to 2× with distinct line endings. Preserve the clipped
guard row until the first scroll. The original and expanded sequences now
match the direct renderer within one channel unit. The [final scroll pairs](final-scroll.csv)
recheck the same pre-scroll binary against the integrated branch, with p50
951.40 → 470.38 µs and p95 1213.88 → 690.42 µs. Other changes accumulated
between builds, so these pairs measure the combined result.
