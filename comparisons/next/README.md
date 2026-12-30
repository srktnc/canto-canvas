# Development probes after phase 246

The numbered CSVs here are local Apple M4 Max regression samples. Release qualification is tracked separately. Independent builds were running on the same machine. Use the
same probe on an idle device before drawing performance conclusions.
247–255 use the release render_sweep example unless noted. Its six scenarios
time 120 frames after 20 warmups and include a GPU completion fence.

## Measurement index

| Phases | Workload |
| --- | --- |
| 247, 248, 250, 253 | Release render_sweep. This is a general regression check and does not isolate multi-output scheduling, clipping or color transitions. |
| 249 | layers_bench, cached and updated composites in microseconds |
| 251 | material_bench, separate passes and chain timing in microseconds |
| 252 | text_sweep, five label scenarios in microseconds |
| 254–255 | record_bench, parallel preparation in nanoseconds. The staging reservation reduces avoidable growth but does not guarantee zero allocations. |
| 256 | [Six-engine comparison](256.csv), milliseconds, single local run. Build comparisons/egui against the current code and supply the existing release binaries for GPUI, Slint and Flutter, then run `python3 comparisons/next/compare.py`. Compare Flutter only against canto-readback. All other timings include a fence. Framework API levels differ. |
| 257–266 | [Headless RJX frontend](../rjx-next/README.md) |
| 267–276 | [Style changes and layout](../css-next/README.md) |
| 277–286 | Incremental release control_tasks probes with shadcn enabled. Each CPU task has 20 warmups and 200 samples. |
| 287–296 | [Studio editor operations](../studio-next/README.md) |
| 297–299 | Desktop native frame probe and cross-check times, mobile build times, WebGPU process wall time. iOS times measure warm relinking. These durations are not frame rates. |
| 300–302 | AccessKit export for 1,000 items, editor resource counters, document_bench after the Unicode endurance test |
| 303–305 | component_bench runtime construction in microseconds, Pages staging and source file listing in milliseconds |
| 306 | Six alternating pairs of the saved phase 246 and new render_sweep binaries, median per-process p50 and p95 in microseconds. |

## Paired frame probe

| Case | Before p50 | After p50 | Change | Before p95 | After p95 |
| --- | ---: | ---: | ---: | ---: | ---: |
| square | 189.15 | 217.10 | +14.8% | 259.30 | 265.15 |
| rounded | 148.50 | 149.25 | +0.5% | 167.45 | 172.25 |
| sparse | 192.10 | 194.20 | +1.1% | 269.55 | 225.20 |
| moving | 226.30 | 227.65 | +0.6% | 279.30 | 274.10 |
| display | 148.85 | 150.55 | +1.1% | 171.50 | 170.85 |
| labels | 356.45 | 359.15 | +0.8% | 431.40 | 405.85 |

The first [six pairs](306.csv) showed a 14.8% increase for square boxes with
large swings in GPU wait. A second [twelve pairs](306-repeat.csv) reversed the
direction for squares. Other median differences stayed below 2% in magnitude
in both sets. Several tail percentiles increased in the repeat. Do not infer a
general speedup. The release probes ran offscreen on the same M4 Max.
Run `python3 comparisons/next/pair.py OUTPUT.csv 12` with the two saved release
executables at target/refactor/sweep-246 and target/refactor/sweep-306.

| Case | Before p50 | After p50 | Change | Before p95 | After p95 |
| --- | ---: | ---: | ---: | ---: | ---: |
| square | 217.10 | 166.00 | -23.5% | 255.10 | 252.20 |
| rounded | 145.95 | 148.50 | +1.7% | 197.00 | 191.65 |
| sparse | 194.00 | 193.70 | -0.2% | 247.25 | 248.80 |
| moving | 224.70 | 227.10 | +1.1% | 290.20 | 323.10 |
| display | 146.05 | 144.50 | -1.1% | 169.10 | 198.30 |
| labels | 349.00 | 355.30 | +1.8% | 400.20 | 473.30 |
