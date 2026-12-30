# Large documents and retained editor rows

Apple M4 Max, Metal, release builds. All times in the tables are microseconds. CSV values are nanoseconds. Each pair alternates execution order. The before and after columns are medians of per-process percentiles.

## Storage choice

The standalone [probe](storage/src/main.rs) compares Ropey 1.6.1 with a line-indexed piece table prototype on normalized UTF-8. Run `cargo run --release --locked --manifest-path comparisons/dynamic/storage/Cargo.toml`. Each process measures 500 edit/revert pairs after 20 warmups. Six rounds per backend. The mixed workload inserts a newline every 40 edits and reads 30 lines before reverting. Construction and full text validation are outside the timer.

| Lines | Operation | Piece table p50 | Rope p50 | Piece table mean | Rope mean |
| ---: | --- | ---: | ---: | ---: | ---: |
| 10000 | middle | 0.208 | 0.250 | 0.245 | 0.284 |
| 10000 | scattered | 0.291 | 0.666 | 0.288 | 0.765 |
| 10000 | newline | 13.062 | 0.625 | 14.725 | 0.659 |
| 10000 | editing | 0.334 | 5.062 | 0.717 | 5.208 |
| 100000 | middle | 0.625 | 0.292 | 0.698 | 0.308 |
| 100000 | scattered | 0.709 | 0.875 | 0.718 | 0.869 |
| 100000 | newline | 146.542 | 0.875 | 147.012 | 0.880 |
| 100000 | editing | 0.750 | 5.646 | 3.856 | 5.667 |

The prototype won on viewport reads, the priority for the interactive editor. Ropey won on line splits and large middle edits without reads. The production piece table limits each index block to 256 lines so splitting a line only repacks nearby blocks and shifts later block origins. The standalone comparison does not establish a winner for all workloads.

Multiline documents promote at 128 KiB when a newline is present. Promotion is one way. Line access borrows a contiguous span. A changed line is copied to the append arena and the last unshared piece supports in-place typing. The arena is compacted when its used length exceeds twice the live document size plus 1 MiB. Edits on extremely long individual lines may still be expensive. Whole-document text() and slices across pieces can materialize a cached flat snapshot after edits. Use len_bytes(), line() and line_range() for viewport operations.

## Public Document API

The [document benchmark](../../examples/document_bench.rs) includes cursor movement, history, insertion and backspace. It discards 320 warmups then measures 400 pairs per case. The viewport workload includes 30 line reads. [pieces](storage/pieces.csv) measures the storage change and [tail](storage/tail.csv) measures the final-piece optimization. [combined](storage/combined.csv) compares against the original before the small-document adjustment. [flat](storage/flat.csv) isolates that adjustment. [final](storage/final.csv) compares the original and final storage over six pairs.

| Lines | Case | Before p50 | After p50 | Change | Before p95 | After p95 |
| ---: | --- | ---: | ---: | ---: | ---: | ---: |
| 100 | middle | 0.292 | 0.333 | +14.0% | 0.334 | 0.334 |
| 100 | newline | 0.416 | 0.416 | +0.0% | 0.459 | 0.459 |
| 100 | viewport | 0.417 | 0.417 | +0.0% | 0.500 | 0.500 |
| 100 | tail | 0.208 | 0.208 | +0.0% | 0.209 | 0.250 |
| 10000 | middle | 9.646 | 0.584 | -94.0% | 9.917 | 0.625 |
| 10000 | newline | 10.771 | 1.667 | -84.5% | 22.021 | 2.000 |
| 10000 | viewport | 9.812 | 1.041 | -89.4% | 19.438 | 1.105 |
| 10000 | tail | 0.209 | 0.167 | -20.1% | 0.250 | 0.209 |
| 100000 | middle | 106.125 | 0.833 | -99.2% | 114.250 | 0.916 |
| 100000 | newline | 123.166 | 3.500 | -97.2% | 234.771 | 6.125 |
| 100000 | viewport | 105.229 | 1.417 | -98.7% | 201.333 | 1.708 |
| 100000 | tail | 0.250 | 0.167 | -33.2% | 0.250 | 0.209 |

## Editor frame

The [dynamic benchmark](../../examples/dynamic_bench.rs) alternates insertion and deletion on a highlighted line in a 10,000-line editor. Each of eight pairs uses 32 warmups and 120 measured frames at 960 × 720. Total time includes GPU completion and excludes presentation. The shared step reduces the number of offscreen vector contexts for multiple editors. This single-editor test measures its overhead.

| Comparison | CPU p50 before → after | Total p50 before → after | Total p95 before → after |
| --- | ---: | ---: | ---: |
| [rows](rows.csv) | 712.750 → 106.041 (-85.1%) | 1026.500 → 321.062 (-68.7%) | 1158.354 → 555.375 (-52.1%) |
| [shared](shared.csv) | 104.438 → 106.333 (+1.8%) | 295.250 → 299.688 (+1.5%) | 520.583 → 530.083 (+1.8%) |
| [retained](retained.csv) | 702.855 → 102.979 (-85.3%) | 1002.730 → 316.771 (-68.4%) | 1104.479 → 562.833 (-49.0%) |
| [editor_final](editor_final.csv) | 709.855 → 104.750 (-85.2%) | 1011.750 → 316.667 (-68.7%) | 1137.104 → 542.458 (-52.3%) |

Rows compares storage-only against retained drawing. Shared compares per-editor and per-canvas vector contexts. Retained compares the original implementation with both optimizations enabled. The last comparison also includes the small-document adjustment.

Build each executable with `cargo build --release --locked -p canto-canvas --example document_bench --example dynamic_bench`. Save each binary separately. Run `python3 comparisons/dynamic/storage/pair.py BEFORE AFTER LABEL` for documents and `python3 comparisons/dynamic/bench.py BEFORE AFTER LABEL` for frames. Use a fresh label.

The retained layer stores one RGBA8 surface per eligible editor (about 2.64 MiB at 960 × 720 physical pixels), plus visible row metadata. Each frame still evaluates style callbacks and composites the surface. Unchanged rows skip rasterization. Content, span, selection and fold changes invalidate affected rows. Scrolling and resizing invalidate the viewport. Carets and preedit remain live. Custom fonts, unsupported transforms, fractional device boundaries, small views and failed surface allocation fall back to direct drawing. Inspect Editor::painted_rows() to count rasterized rows.
