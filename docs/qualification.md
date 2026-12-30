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
