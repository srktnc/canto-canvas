# Modular workspace measurements

Start at 5f63a8c on the 177–226 verification branch. [Original graph](before.md).
For every phase run the workspace all-target, all-feature check and dependency guard,
then `CANTO_RESULTS=comparisons/modular python3 comparisons/workspace/run.py PHASE`.
The release probe uses six offscreen scenarios, 20 warmup frames and 120 timed frames
per scenario in three serial processes. The summary gives median per-run frame p50
in microseconds including GPU completion, executable size in bytes and warm build
time in seconds. The build time depends on cache invalidation. These samples detect
render regressions and do not measure compiler, editor or widget correctness.
