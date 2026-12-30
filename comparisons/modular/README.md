# Modular workspace measurements

Start at 5f63a8c on the 177–226 verification branch. [Original graph](before.md).
For every phase run the workspace all-target, all-feature check and dependency guard,
then `CANTO_RESULTS=comparisons/modular python3 comparisons/workspace/run.py PHASE`.
The release probe uses six offscreen scenarios, 20 warmup frames and 120 timed frames
per scenario in three serial processes. The summary gives median per-run frame p50
in microseconds including GPU completion, executable size in bytes and warm build
time in seconds. The build time depends on cache invalidation. These samples detect
render regressions and do not measure compiler, editor or widget correctness.

## Paired comparison

Apple M4 Max, Metal. Six pairs of the saved phase 227 and 246 binaries ran
in alternating order. After generating both executables use
`python3 comparisons/modular/pair.py OUTPUT.csv` with a new output path.
The table reports median per-process frame percentiles in microseconds.
[Raw samples](paired.csv) and [phase summary](summary.csv).

| Case | Before p50 | After p50 | Change | Before p95 | After p95 |
| --- | ---: | ---: | ---: | ---: | ---: |
| square | 168.45 | 167.10 | -0.8% | 246.50 | 244.15 |
| rounded | 139.85 | 139.25 | -0.4% | 154.80 | 168.75 |
| sparse | 190.30 | 188.85 | -0.8% | 219.10 | 224.65 |
| moving | 224.05 | 224.95 | +0.4% | 283.40 | 284.10 |
| display | 139.35 | 138.60 | -0.5% | 155.40 | 159.70 |
| labels | 357.00 | 356.80 | -0.1% | 407.85 | 408.45 |

All median changes were under 1% in magnitude. Some p95 values increased,
especially rounded boxes. This sample does not establish a throughput gain.
Draw, upload and reuse counters matched across pairs. The default sweep
executable grew from 12,699,136 to 12,723,680 bytes. The workspace grew from
30 to 60 packages. The core-only facade resolves five normal package names,
including the facade itself. Run `python3 tools/check-modules.py` for the
feature matrix on the current host.
