# Editor and line plot measurements

Build `cargo build --offline --locked --release --example controls_bench` on the two consecutive revisions of each phase and keep separate binaries. Run four times per binary, alternating execution order. The Apple M4 Max results below are medians of four p50s in microseconds, with 10 warmups and 60 measured operations each.

| Operation | Before | After |
| --- | ---: | ---: |
| [114](p114.csv) literal search, 500 matches on one Unicode line | 8144.96 | 11.15 |
| [114](p114.csv) ASCII control case, 500 matches | 2.36 | 2.50 |
| [115](p115.csv) 20,000-sample line on 640×320 RGBA8 | 555.32 | 308.38 |

Search includes checking both UTF-8 match boundaries, without drawing or indexing time. ASCII results did not improve. The chart includes GPU completion and excludes presentation. Dense lines retain first, last, minimum and maximum samples in temporal order per bucket. Intermediate subpixel variations can disappear. Plot::line_at queries the original data.
