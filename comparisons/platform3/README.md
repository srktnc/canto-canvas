# Platform and release measurements

Phases 377–382 refer to integrated commit 423dc5e. They cover the default
shadcn-enabled application. Times include shared build activity. A cross check
validates compiler compatibility. Hardware, drivers, presentation and assistive
technology require separate native runs.

| Phase | Probe and limits |
| --- | --- |
| [377](377.json) | Windows MSVC cross check, DX12 hardware pending |
| [378](378.json) | Linux GNU cross check, native Vulkan and compositor pending. Rechecked in 11.20 s after D-Bus lockfile changes. |
| [379](379.json) | Apple M4 Max, Metal frame and window probes at 2×. A second scale was unavailable. |
| [380](380.json) | Android arm64 type check. No APK or connected device. |
| [381](381.json) | Apple mobile simulator and hardware executable builds, local ad-hoc signatures and Mach-O targets. No execution. |
| [382](382.json) | Three Chrome Metal runs and three SwiftShader runs. Browser wall times include startup, input and resize. |
| [383](383.csv) | 60 four-editor creation and teardown cycles with profiling. Run `python3 tools/check-editor-soak.py comparisons/platform3/383.csv`. [Advisory counts](advisories.json) cover the listed lockfiles on the audit date. Five unmaintained warnings in the main lockfile remain. |
| [384](384.csv) | RC import compilation, public facade contracts, six feature configurations and C ABI tests. Timing sample from the release RJX compiler probe. |
| [385](385.csv) | Five local Pages staging times after one warmup. The browser check opened every example image, switched themes and filtered the gallery at 320, 390, 768 and 1440 CSS pixels. |
| [386](386.csv) | Eight pairs of phase 306 and current offscreen release binaries. Each process used 20 warmups and 120 timed frames per case. |

## Default renderer

The paired test uses the standard UI backend, distinct from the experimental
GPU text and indirect rendering paths in [render3](../render3/README.md).
Run `python3 comparisons/platform3/pair.py OUTPUT.csv 8` after saving the two
render_sweep binaries in target/refactor as sweep-306 and sweep-386. Times are
medians of per-process percentiles in microseconds. Positive changes mean
higher frame latency.

| Case | Before p50 | After p50 | Change | Before p95 | After p95 |
| --- | ---: | ---: | ---: | ---: | ---: |
| square | 171.20 | 178.90 | +4.5% | 243.25 | 244.60 |
| rounded | 154.75 | 154.75 | +0.0% | 161.20 | 164.95 |
| sparse | 194.65 | 195.10 | +0.2% | 213.60 | 214.25 |
| moving | 226.10 | 226.35 | +0.1% | 243.75 | 250.50 |
| display | 151.65 | 153.85 | +1.5% | 159.70 | 164.70 |
| labels | 348.45 | 349.90 | +0.4% | 381.05 | 379.25 |

The default path missed the proposed 150, 160 and 200 µs goals for static,
group and independent tile motion in the [framework comparison](../render3/316.csv).
This run does not demonstrate an overall speedup.
