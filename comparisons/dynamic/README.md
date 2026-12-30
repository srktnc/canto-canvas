# Live editing and nested tree benchmarks

Apple M4 Max, Metal, release build. Eight pairs alternate the order of the two executables. Each process discards 32 warmups per case. Values are medians of per-process percentiles in microseconds. The CSV files use nanoseconds. Each stage compares against its immediate predecessor. The final comparison runs the original and finished binaries directly.

| Stage | Workload | Before p50 | After p50 | Change | Before p95 | After p95 |
| --- | --- | ---: | ---: | ---: | ---: | ---: |
| [history](history.csv) | tail | 1.750 | 0.250 | -85.7% | 1.792 | 0.292 |
| [history](history.csv) | middle | 11.875 | 9.646 | -18.8% | 12.084 | 9.854 |
| [editor](editor.csv) | editor_frame | 1067.312 | 1041.417 | -2.4% | 1166.396 | 1121.104 |
| [tree](tree.csv) | paint_class | 346.478 | 4.792 | -98.6% | 428.417 | 5.438 |
| [tree](tree.csv) | change_text | 471.709 | 113.770 | -75.9% | 694.000 | 132.958 |
| [flow](flow.csv) | change_text | 112.833 | 108.105 | -4.2% | 162.375 | 206.000 |
| [caret](caret.csv) | editor_frame | 1074.125 | 1025.916 | -4.5% | 1215.708 | 1164.562 |
| [final](final.csv) | tail | 1.729 | 0.250 | -85.5% | 1.792 | 0.292 |
| [final](final.csv) | middle | 11.896 | 9.792 | -17.7% | 12.604 | 10.021 |
| [final](final.csv) | paint_class | 348.813 | 4.750 | -98.6% | 540.980 | 5.375 |
| [final](final.csv) | change_text | 474.063 | 106.229 | -77.6% | 728.562 | 123.584 |
| [final](final.csv) | editor_frame | 1133.896 | 1074.438 | -5.2% | 1336.646 | 1286.479 |

## Scope

- **tail and middle** measure 600 insert/backspace pairs on a document containing 10,000 repeated source lines and a full undo queue. Moving the suffix and updating subsequent line offsets still cost more for middle edits.
- **editor_frame** alternates insertion and deletion on a highlighted line in a 960 × 720 offscreen editor. Each of 120 frames includes GPU completion. CPU time in the CSV stops after submission. This excludes window presentation and OS input delivery.
- **paint_class and change_text** measure 240 class switches or label replacements including layout on a retained 3,921-element nested flex tree with fixed-size rows. These are CPU timings without rendering. Resizing, reordering, changing animation membership or changing a batch can require additional work.

Use the same toolchain for each checkout. Build with `cargo build --release --locked -p canto-canvas --example dynamic_bench` and save each executable separately. Run `python3 comparisons/dynamic/bench.py /path/to/before /path/to/after new-label`. The baseline includes just the benchmark added after 0685c86. Timing variation is most visible in GPU completion and tail percentiles.
