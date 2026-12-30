# Workspace migration probes

[Original package graph](before.md) at 54d20f3. Run `python3 tools/workspace.py` to print the current graph. Layers count the longest local dependency path, including optional and target-specific edges but excluding dev dependencies. The graph checker rejects cycles and public packages requiring unpublished path dependencies.

Before extraction, compiler validation uses Ui, Ui construction uses CompiledNode, style resolution uses layout and paint, and window accessibility calls Ui. Moving those modules wholesale would introduce dependency cycles. Extract reusable data, parsing and algorithms first. Keep host adapters at the boundary. Keep applications out of library dependencies.

From the repository root run `python3 comparisons/workspace/run.py LABEL` with a fresh label after each migration. Requires a populated Cargo cache and a GPU. The command builds the release render_sweep target, saves its binary under target/refactor, then runs three sequential processes. Each scenario warms up for 20 frames and measures 120 frames offscreen at 1280 × 800. The summary records median run p50 in microseconds including GPU completion. See the individual CSVs for CPU and p95. Build seconds use a shared warm target and include the current phase's invalidation. They cannot be compared as clean build times. Executable bytes refer to render_sweep. The baseline was taken before phase 161 on Apple M4 Max, Metal.

## Phase 176 comparison

Apple M4 Max, Metal, macOS 27.2.1, Rust and Cargo 1.100.1. The baseline is 54d20f3. The final build uses the phase 175 code with phase 176 measurement scripts. Six pairs of release binaries ran serially with alternating order. The table shows medians of per-process frame percentiles in microseconds. Negative changes mean lower latency. Draw counts, uploaded and reused instances and instance buffer sizes matched for all pairs.

| Workload | Baseline p50 | Final p50 | Change | Baseline p95 | Final p95 | Change |
| --- | ---: | ---: | ---: | ---: | ---: | ---: |
| square | 272.15 | 232.65 | -14.5% | 892.10 | 430.95 | -51.7% |
| rounded | 247.45 | 190.05 | -23.2% | 428.65 | 372.95 | -13.0% |
| sparse | 306.15 | 269.70 | -11.9% | 617.85 | 537.60 | -13.0% |
| moving | 363.10 | 347.80 | -4.2% | 547.70 | 553.90 | +1.1% |
| display | 218.70 | 233.60 | +6.8% | 403.95 | 395.85 | -2.0% |
| labels | 1,005.65 | 1,213.70 | +20.7% | 1,362.90 | 1,690.65 | +24.0% |

| Metric | Baseline | Final | Change |
| --- | ---: | ---: | ---: |
| rss_bytes | 40,067,072.00 | 41,197,568.00 | +2.8% |
| exe_bytes | 11,509,920.00 | 11,697,392.00 | +1.6% |
| cargo check clean (s) | 24.92 | 23.80 | -4.5% |
| cargo check unchanged (s) | 0.24 | 0.58 | +144.5% |
| cargo check touch-lib (s) | 0.56 | 0.78 | +38.1% |

Peak RSS comes from macOS /usr/bin/time -l for each process, repeated across its six rows in [paired.csv](paired.csv). It does not isolate GPU memory. [Build checks](checks.csv) use one fresh target directory per revision, an offline registry cache, and cargo check --lib -p canto-canvas. The last check touches only src/lib.rs. These are individual checks, without release code generation or linking. Run-to-run variation and cache effects limit generalization.

To repeat, save both binaries with run.py on the corresponding checkouts using the same CARGO_TARGET_DIR and fresh output paths. Run python3 comparisons/workspace/compare.py from the final repository on macOS with both revisions in Git history. The script reads target/refactor/sweep-baseline and target/refactor/sweep-176 and replaces paired.csv and checks.csv.

Set CANTO_RESULTS to the same fresh absolute directory for all three commands to keep tracked CSV files unchanged. Run the final run.py by absolute path from the baseline checkout when generating the baseline binary.

The labels case was slower in five of six pairs. Investigate this separately before treating package boundaries as a rendering optimization. The display case also had higher median latency. Four box workloads had lower median latency in this sample.
