# Display list replay

Apple M4 Max, Metal. Each comparison alternates two release executables over eight pairs. The table shows medians of eight per-process frame percentiles in microseconds. Each process runs the original render_sweep workloads with 20 warmup and 120 measured frames at 1280 × 800. CPU includes submission. Total includes waiting for GPU completion. The wait column in the CSV includes scheduling and synchronization. Percentiles are independent and cannot be added.

| Comparison | Case | CPU p50 before → after | Total p50 before → after | Total p95 before → after |
| --- | --- | ---: | ---: | ---: |
| [repeat](repeat.csv) | display | 40.50 → 40.30 (-0.5%) | 205.45 → 207.45 (+1.0%) | 353.50 → 356.80 (+0.9%) |
| [repeat](repeat.csv) | labels | 686.55 → 694.75 (+1.2%) | 953.80 → 955.55 (+0.2%) | 1418.65 → 1351.10 (-4.8%) |
| [fills](fills.csv) | display | 36.45 → 19.05 (-47.7%) | 188.65 → 228.65 (+21.2%) | 253.90 → 308.30 (+21.4%) |
| [fills](fills.csv) | labels | 645.30 → 637.95 (-1.1%) | 952.90 → 909.50 (-4.6%) | 1311.90 → 1127.00 (-14.1%) |
| [direct](direct.csv) | display | 24.10 → 23.30 (-3.3%) | 190.30 → 192.35 (+1.1%) | 363.95 → 496.20 (+36.3%) |
| [direct](direct.csv) | labels | 723.55 → 747.60 (+3.3%) | 1016.65 → 1060.00 (+4.3%) | 1958.00 → 1927.30 (-1.6%) |
| [labels](labels.csv) | display | 23.00 → 21.35 (-7.2%) | 193.25 → 187.80 (-2.8%) | 357.65 → 323.05 (-9.7%) |
| [labels](labels.csv) | labels | 722.40 → 344.05 (-52.4%) | 972.45 → 576.10 (-40.8%) | 1496.20 → 923.70 (-38.3%) |
| [final](final.csv) | display | 35.95 → 18.25 (-49.2%) | 183.50 → 163.40 (-11.0%) | 211.50 → 184.50 (-12.8%) |
| [final](final.csv) | labels | 629.35 → 313.25 (-50.2%) | 863.55 → 495.85 (-42.6%) | 965.45 → 571.90 (-40.8%) |

- **repeat** compares the saved 54d20f3 and phase 176 executables. The large differences seen during migration did not recur. The source diff for display replay mainly changed module visibility. The measurements cannot establish a causal link to crate boundaries.
- **fills** compares phase 176 with the first retained implementation. The previous code validated and rebuilt 1,000 unchanged instances each frame despite zero upload bytes. Retention reduced CPU work but needed an additional 73,728 bytes of GPU instance storage and showed longer waits.
- **direct** compares retained bundles with reuse of the most recent transient buffer. This recovered those bytes. Changes to the list, other box runs, target dimensions, format or scale prevent unsafe reuse.
- **labels** compares direct replay with cached glyph positions for 180 labels. The previous path called fill_text for each label on every frame. The new path prepares a single run for compatible lists of at least 16 labels, up to 16,384 glyphs. It stores one scale per list. Different scales, fallback glyphs, custom fonts, mixed lists and custom vector state use the standard path.
- **final** compares phase 176 directly against the finished implementation, including the guard for pending box data. These results describe static display lists. They do not measure editable text or arbitrary UI trees.

Build each revision separately using `cargo build --locked --release -p canto-canvas --example render_sweep`. Save a copy of each executable, then run `python3 comparisons/replay/bench.py /path/to/before /path/to/after fresh-name`. A new CSV is written beside the script.
