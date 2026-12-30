# Editor and line plot measurements

Build `cargo build --offline --locked --release --example controls_bench` on the two consecutive revisions of each phase and keep separate binaries. Run four times per binary, alternating execution order. The Apple M4 Max results below are medians of four p50s in microseconds, with 10 warmups and 60 measured operations each.

| Operation | Before | After |
| --- | ---: | ---: |
| [114](p114.csv) literal search, 500 matches on one Unicode line | 8144.96 | 11.15 |
| [114](p114.csv) ASCII control case, 500 matches | 2.36 | 2.50 |
| [115](p115.csv) 20,000-sample line on 640×320 RGBA8 | 555.32 | 308.38 |

Search includes checking both UTF-8 match boundaries, without drawing or indexing time. ASCII results did not improve. The chart includes GPU completion and excludes presentation. Dense lines retain first, last, minimum and maximum samples in temporal order per bucket. Intermediate subpixel variations can disappear. Plot::line_at queries the original data.

## Tab traversal

Run `cargo run --release --locked --example focus_bench` on 3750a64 and the navigation cache revision. The [four paired rounds](p118.csv) alternate executable order and use 10,000 buttons with or without explicit positive indices. With 20 warmups and 120 measured Tab events, the median p50 changed from 133.46 to 0.21 µs for default order and 366.71 to 0.33 µs with explicit priorities. This compares against the first tabindex implementation, excludes initial sorting and rendering, and measures a fully enabled tree. Long runs of hidden or disabled controls still require scanning candidates.

## Batched tree responses

On an Apple M4 Max, the [median of eight alternating pairs](tree.csv) for
64 successful lazy responses near the start of 10,000 roots was 5,775,000 ns
individually and 301,271.5 ns in one batch. Tree construction and issuing
requests are outside the timer. Compare release builds of `tree_batch` with
`python3 comparisons/controls/pairs.py BEFORE AFTER tree` using a fresh
output path. The original loop is also available with `--individual`.
This measures the large batch case. Single requests can use `resolve`.

## Static graph panning

[Eight interleaved pairs](graph.csv) compare graph_bench on Apple M4 Max
using Metal, release with the code feature, 5,000 nodes, 4,950 links, 960 × 640.
Median p50 was 925.915 µs for full traversal and 626.025 µs indexed. Median
p95 was 1,820.315 and 1,420.020 µs. Each process warms up 10 frames and
samples 60, waiting for GPU completion. Index creation and window presentation
are excluded. Rebuild the index after geometry changes. The current example
also accepts `--linear` to disable indexing.

## Large file analysis

[Eight alternating pairs](analysis.csv) used
`cargo build --release --locked --features code --example analysis_bench`.
On an Apple M4 Max, the median p50 for an insert, analysis sync, prefix
lookup, backspace and sync fell from 1,287,917 to 459 ns. Median p95 fell
from 1,354,104.5 to 604.5 ns. Each process discards 20 warmups and measures
120 operations on 100,000 Rust lines. Both versions skip full parsing above
the large-file cutoff. The new path reads the current line and counts directly
from the piece table. Whole-document validation, LSP traffic, syntax painting
and GPU work are outside this measurement.
