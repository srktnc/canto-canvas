# 1.0 qualification evidence

## Desktop surfaces (217–219)

Run `cargo run --locked -p canto-canvas --example window_probe --features desktop`.
This creates a window, checks pointer dispatch against the button geometry and
presents twice. Append `-- --mixed-dpi` to require a frame after moving to a
second monitor with another scale. The probe fails without a scale transition.
Use `cargo run --locked -p canto-canvas --example rhi_probe -- BACKEND` with
the backend below to verify stable pixels and animated boxes offscreen.

| Host | Verified in development | Required on a release candidate |
| --- | --- | --- |
| Windows x86-64 MSVC | Both examples checked with desktop features from macOS | Run on Windows with dx12, two scales, minimize, restore and reconnect a monitor. |
| Linux x86-64 GNU | Both examples checked from macOS. The Linux workflow asserts X11 and Wayland window handles separately. | Run `sh tools/linux-surfaces.sh` on Linux and test actual compositor placement, clipboard, focus and Vulkan hardware. |
| Apple M4 Max | Metal static, group and independent box checks passed. Two 800 × 480 BGRA8 frames at 2× and all three desktop service unit tests passed. | A single monitor was available. The mixed-DPI check correctly failed. Verify monitor changes and interactive native services. |

Cross checks used the Rust 1.100.1 standard library sources with the local
build-std setup. They cover type checking, without running the target OS.

## Web and mobile (220–221)

The [Orbit instructions](portable.md) reproduce the web checks. Both arm64
iOS executables (simulator and device) linked and their local ad-hoc bundles
passed codesign verification. Android arm64 passed cargo check. No simulator
runtime, attached phone or Android SDK was available. The desktop recreation
test recovered count, zoom and rotation on a new GPU without retaining active
touches. A separate IME replay covers Japanese, Turkish and emoji composition
across keyboard dismissal. Before sign-off, repeat on physical Android and
iOS devices, including multi-touch cancellation, background/resume, keyboard
dismissal, memory pressure and rotation.

## Screen readers (222)

Run `cargo run -p canto-canvas --locked --features desktop --example reader_probe`.
With VoiceOver on macOS, NVDA on Windows and Orca on Linux, tab to Mute
audio, toggle it twice, adjust Volume and tab again. Record the reader,
version, speech output, focus order and result. Expect the switch state and
a polite Sound off/on announcement, a changing slider value and focus
returning to Mute audio without stopping on Unavailable.

The automated AccessKit action and keyboard replay passed at 1×, 1.25× and
2×. No spoken output has been verified.

## Resilience and API (223–224)

Run `cargo test -p canto-canvas --release --locked --test endurance -- --include-ignored`
for deterministic edits, docking, CSS mutation and differential layout.
12,427 of 20,000 generated inputs reached initial layout. After class changes,
the retained and fresh views agreed on acceptance and geometry. Repeated input
combinations are possible. For process and GPU counts see the
[editor cycle report](../comparisons/qualification/README.md).

The [import fixture](../tests/rc2_imports.rs) was derived by traversing named
public module entries and explicit re-exports in macOS all-feature rustdoc
JSON for tag v1.0.0-rc.2. All 93 imports resolve. The facade retains audio,
code, desktop and profiling and adds optional terminal and gamepad support.
The workspace graph has 56 publishable libraries and four private members.
C ABI v1 and v2 signatures in bindings/canto.h are unchanged from 41b376c.
The bridge's three tests passed. Sessions agreed in C11, C++17, C#, Node
and Python. LuaJIT was absent.

Before freezing the API, review method signatures, trait implementations,
feature combinations, target-specific exports and behavior. The import
fixture cannot detect changes inside those items. In particular, development
consumers constructing FrameSample exhaustively must account for the new
fields, for example with struct update syntax and Default::default().

## Distribution and decision (225–226)

**Hold stable 1.0.** Keep the current preview version. Do not infer release
approval from a green local build. The release owner should verify the
following against the same candidate revision.

- All five GitHub jobs complete successfully, including the package and
  [offline consumer audit](release.md#package-audit).
- Native Windows and Linux, mixed display scaling, the supported mobile
  devices and the screen reader matrix above have recorded outcomes.
- Public API changes and feature support are reviewed, remaining performance
  outliers have an agreed budget, and longer endurance runs are approved.
- Distribution artifacts use the intended signing identity. The local
  reader probe and iOS previews have ad-hoc signatures only. Developer ID,
  notarization, store signing and registry publication remain separate.

For the local reader bundle run
`python3 tools/macos-bundles.py --only examples/reader_probe`. The script
checks the signature and includes source and font licenses.

## Phase 306 decision

Keep the 1.0.0-rc.2 preview version. The public registry and signed distribution
remain under maintainer control. Recheck the exact proposed release commit with
`python3 tools/ci-status.py HEAD` and `sh tools/verify-packages.sh` before review.

| Evidence | Scope and remaining work |
| --- | --- |
| Desktop | [Probe records](../comparisons/next/297.jsonl) cover real Metal at 2× and cross-target checks for Windows and Linux. Run `python3 tools/desktop-check.py` on each native desktop. Repeat with `--mixed-dpi` on a multi-monitor host. |
| Mobile | [Build records](../comparisons/next/298.json) cover the simulation and device executables with ad-hoc signature checks and Android type checking. Reproduce with `sh tools/mobile-check.sh`. Android APK, physical devices and interactive testing remain open. |
| Web | [Six browser probes](../comparisons/next/299.json) verified Orbit input, resize and changing pixels on Metal and SwiftShader. Use `sh tools/webgpu-check.sh` with installed toolchains. |
| Accessibility | The automated tree, switch, slider and keyboard tests include explicit selection and tree level. Spoken feedback from VoiceOver, NVDA and Orca still needs human verification. |
| Resources | [Thirty cycles](../comparisons/next/301.csv) returned to eight backend buffers and two textures after dropping four editors. Run `python3 tools/check-editor-soak.py comparisons/next/301.csv`. This bounded sample cannot establish leak freedom. |
| API | [Adapter signatures](../tests/module_contracts.rs), the RC2 import fixture and isolated dependency checks passed. Complete method and behavior review remains open. |

The platform checks used f668f3d. The later accessibility changes and final
release tooling still require verification on the release revision. A queued
workflow or absent physical-device evidence cannot qualify a stable build.

## Phase 386 decision

Keep development on the preview version. [Updated evidence](../comparisons/platform3/README.md)
includes the default theme, the browser and native builds, dependency audits,
the 60-cycle resource probe and paired frame measurements. The shader and
glyph experiments remain opt-in. Public API review and performance sign-off
are outstanding. The recorded native checks cover the revision in each report.
Repeat against any release tag, including after security updates.

A release still needs green GitHub jobs, native DX12 and Vulkan runs, mixed-DPI
coverage, real mobile input and resume, spoken reader results, signing and
maintainer approval. The site is staged locally by `python3 tools/pages.py`.
Source archives can be verified offline from a clean checkout using
`sh tools/verify-packages.sh`. Neither command publishes artifacts.
