# Canto Orbit

[Orbit](../examples/portable/main.rs) uses one Rust scene and a [declarative view](../examples/portable/view.ui) on desktop, web and mobile. Use the arrow keys or tap the buttons to change the counter. Two fingers rotate and scale the ring. A second contact cancels a pending button press.

## Desktop

Run `cargo run --locked --example portable`. For controller input add `--features gamepad`. On Linux install the libudev development package as well. If the host has no gamepad backend, the counter still accepts pointer and keyboard input.

## WebGPU

Use a WebGPU-capable browser on localhost. Match the wasm-bindgen CLI version to Cargo.lock. These commands assume the default Cargo target directory.

```sh
rustup target add wasm32-unknown-unknown
cargo install wasm-bindgen-cli --locked --version 0.2.131
cargo build --release --locked --target wasm32-unknown-unknown --example portable
wasm-bindgen --target web --out-dir target/orbit-web target/wasm32-unknown-unknown/release/examples/portable.wasm
cp examples/portable/index.html target/orbit-web/
python3 -m http.server 8000 --bind 127.0.0.1 --directory target/orbit-web
```

Open [Orbit](http://127.0.0.1:8000/) and press **+**. The counter should change from 0 to 1. Stop the server with Ctrl+C. The browser host attaches winit to the existing canvas and acquires the GPU asynchronously. With Playwright installed run `node tools/orbit-web.cjs target/orbit-web MODE`.
The development build passed keyboard, pointer, readback and resize checks in
`software` (Chromium SwiftShader), `chrome` (Apple Metal 3) and `webkit`
(Apple GPU). Chrome mode rejects software fallback. The WebKit test uses
Playwright's engine build. For another installed engine try `firefox`.

## Mobile build checks

On an Apple silicon Mac with Xcode and an iOS simulator SDK, run

```sh
rustup target add aarch64-apple-ios-sim aarch64-linux-android
cargo build --locked --target aarch64-apple-ios-sim --example portable
cargo check --locked --target aarch64-linux-android --example orbit_android
```

The first command after setup links a simulator executable. The Android check covers the [NativeActivity entry point](../examples/portable/android.rs). After the iOS build, run `python3 tools/ios-preview.py` on macOS to produce `target/mobile/Orbit.app`. With an available booted simulator use `xcrun simctl install booted target/mobile/Orbit.app` and `xcrun simctl launch booted dev.canto.orbit`.

For an arm64 Android APK, set ANDROID_HOME and ANDROID_NDK_HOME, install platform 35 and build tools 35.0.0, and put a JDK and zip on PATH. Run `sh tools/android-preview.sh`. It checks the native entry point, packs the [manifest](../examples/portable/AndroidManifest.xml), aligns the APK and verifies a disposable local signature. Each build has a new key, so it cannot update an existing installation in place. Physical device, lifecycle and gamepad checks and store signing remain open.

## Local tools

Build `cargo build --release --locked --bin canto-mcp`. Set the absolute executable path in a local MCP client as a stdio command, without arguments. Each process keeps its own current view. Send `canto_set_view` with inline `ui` and `css`, then use `canto_layout` with optional integer `width` and `height` or `canto_inspect` with an element `id`. Invalid views leave the previous revision intact. Viewport dimensions range from 1 to 8192 and each line is limited to 256 KiB. The server has no file or command tools.

To build a VSIX and a JetBrains TextMate grammar locally, follow the [editor instructions](../editors/vscode/README.md). These artifacts are for manual installation.

### Inline AI tools

`canto_schema` returns the CLI catalog. Supply optional JSON props with an inline Component in `canto_set_view`. The server rejects includes and checks loop cardinality before rendering. `canto_validate` accepts the same arguments without replacing the active revision. `canto_snapshot` returns a PNG image block from the active layout at time zero. It needs a GPU adapter and accepts at most 4,194,304 pixels. No application callbacks or project files are run. The server is a local developer tool, not a sandbox for hostile templates.

Use `canto_recipe` with a name such as mixer. Send its ui, css and props to `canto_set_view`, then send its steps array to `canto_interact`. The latter returns target IDs, named events, slider values and focus. The updated state remains in this session. Use `canto_snapshot` before and after interactions to compare frames. The revision identifies source replacements, not individual actions. [Interaction format](components.md#automated-interaction-and-visual-comparison).

### Browser interaction smoke test

After creating target/orbit-web, run `node tools/orbit-web.cjs` with Playwright and its Chromium headless shell installed. This serves only the three local Orbit files on an ephemeral loopback port. The probe checks the accessible count, keyboard and mouse interaction, output changes and canvas resize. Chromium uses software WebGPU. This test does not measure hardware GPU speed.

### Lifecycle and device bundles

Orbit keeps the Android counter, rotation and zoom in state shared with the scene initializer. The Android event loop calls Scene::suspended before releasing windows. Restore logical state on recreation, without retaining touch capture or device resources. This covers in-process suspension only.

For a device build on an Apple silicon host with Xcode, build the portable example for aarch64-apple-ios, then run `python3 tools/ios-preview.py --device`. This creates an ad-hoc signed target/mobile/device/Orbit.app for inspection. Installing to physical iOS hardware requires an appropriate development identity and provisioning. The no-argument script still creates the separate simulator bundle.
