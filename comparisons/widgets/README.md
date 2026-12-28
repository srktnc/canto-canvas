# Widget costs on Apple M4 Max

Run `cargo run --locked --release --example widget_bench`. The dropdown workload includes GPU completion but excludes presentation. Tree and edit are CPU-only model operations without layout or drawing. Each row uses 20 warmups and 120 samples. The comparisons alternate old and new binaries in four rounds. Values are median p50 microseconds.

| Change | Before | After |
| --- | ---: | ---: |
| [106](p106.csv) Open 256-item dropdown on 640×480 | 536.98 | 235.48 |
| [107](p107.csv) Toggle the final root with one child in a 100,000-root tree | 1118.67 | 0.083 |
| [108](p108.csv) Replace one character in a fixed cell of 100,000 unsorted, unfiltered rows | 291.84 | 0.0095 |

The last branch is the best case. A branch near the beginning can still move and reindex the remaining rows. Editing an active filter, group or sort key still rebuilds the view. At sub-microsecond scales individual timer readings are coarse. Phase 108 uses groups of 32 alternating edits per measurement on both builds to resolve the timer floor. To reproduce the comparison use the same final example with the two library revisions and separate target directories. The earlier phases measured single operations.
