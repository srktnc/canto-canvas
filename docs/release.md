# Local release candidate

The source package is licensed under MIT OR Apache-2.0. The bundled fonts carry separate SIL Open Font Licenses in the fonts directory. The source archive, local macOS binaries and Git checkout are separate deliverables. No registry upload, Git push, tag or public deployment is part of verification.

## Reproduce locally

Use stable Rust, a native desktop, and a working graphics adapter. From the repository root run

```sh
cargo fmt --check
cargo clippy --locked --all-features --all-targets -- -D warnings
cargo test --locked --all-features --all-targets -- --include-ignored --test-threads=1
cargo doc --locked --all-features --no-deps
cargo build --release --locked --all-features --bins --examples
cargo package --locked --all-features
```

The two screenshot tests use the checked-in Motion Studio and Canto Studio references. They fail if over 0.1% of pixels differ by more than 12 in any channel. Review differences before accepting new baselines. The ignored GPU unit tests also verify layer ordering, dirty rectangles, shader validation, and the absence of child uploads when a retained group moves.

The CPU-only test suite skips the ignored graphics checks by default. [CI](../.github/workflows/verify.yml) defines macOS, Linux and Windows builds and uses Mesa for separate Linux GPU tests. Each platform still needs interactive verification of its window manager and native services before a stable release.

## Native services

Enable `desktop` to use `canto-studio`, file dialogs, notifications and the AccessKit adapter. The main Motion Studio window exposes retained buttons, sliders and labels. App-specific Canvas controls require explicit accessibility descriptions. Use `cargo run --features desktop --example desktop` to open two native windows. Press O to choose a file, drop a file on the window or press N to request a notification. The secondary window is transparent and draggable. Supply `-- --tray` on macOS or Windows for a tray menu. The example also installs a native application menu on macOS. OS permissions and service availability can affect the result.

## Scope of validation

The local build and rendering checks were performed on Apple silicon macOS. Native IME and clipboard event routing, assistive technology behavior, platform notifications and Windows/Linux runtime behavior have not been verified interactively. A local macOS leaks check on the CLI validation process is a narrow smoke check. It cannot certify a long-running interactive editor or GPU workload as leak-free. GPU resources and font caches should be profiled with representative application data.

Use the [benchmark instructions](../comparisons/README.md) to reproduce the measured workloads. Keep the raw data and device details. Architecture targets remain engineering goals when measured timings exceed them.
