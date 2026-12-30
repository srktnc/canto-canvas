# Release candidate verification

The source package is licensed under MIT OR Apache-2.0. The bundled fonts carry separate SIL Open Font Licenses in the fonts directory. The source archive, local macOS binaries and Git checkout are separate deliverables. The GitHub prerelease distributes source. Registry publication is a separate maintainer action.

## Reproduce locally

Use stable Rust, a native desktop, and a working graphics adapter. From the repository root run

```sh
cargo fmt --all --check
cargo clippy --workspace --locked --all-features --all-targets -- -D warnings
cargo test --workspace --locked --all-features --all-targets -- --include-ignored --test-threads=1
RUSTDOCFLAGS="-D warnings" cargo doc --workspace --locked --all-features --no-deps
cargo build --release --locked --all-features --bins --examples
cargo run --locked --release --example tracks
export CARGO_TARGET_DIR="$PWD/target/release-check/$(git rev-parse HEAD)"
cargo package --workspace --exclude canto-cli --exclude canto-studio --exclude canto-mcp --exclude canto-3d --all-features --locked
python3 tools/audit-release.py
```

The two screenshot tests use the checked-in Motion Studio and Canto Studio references. They fail if over 0.1% of pixels differ by more than 12 in any channel. Review differences before accepting new baselines. The ignored GPU unit tests also verify layer ordering, dirty rectangles, shader validation, and the absence of child uploads when a retained group moves.

The CPU-only test suite skips the ignored graphics checks by default. [CI](../.github/workflows/verify.yml) defines macOS, Linux and Windows builds and uses Mesa for separate Linux GPU tests. Each platform still needs interactive verification of its window manager and native services before a stable release.

## Native services

Enable `desktop` to use `canto-studio`, file dialogs, notifications and the AccessKit adapter. The main Motion Studio window exposes retained buttons, sliders and labels. App-specific Canvas controls require explicit accessibility descriptions. Use `cargo run --features desktop --example desktop` to open two native windows. Press O to choose a file, drop a file on the window or press N to request a notification. The secondary window is transparent and draggable. Supply `-- --tray` on macOS or Windows for a tray menu. The example also installs a native application menu on macOS. OS permissions and service availability can affect the result.

## Scope of validation

The local build and rendering checks were performed on Apple silicon macOS. GitHub Actions checks the three desktop operating systems. See [the workflow runs](https://github.com/srktnc/canto-canvas/actions/workflows/verify.yml) for revision-specific results. Native IME and clipboard event routing, assistive technology behavior, platform notifications and Windows/Linux runtime behavior have not been verified interactively. A local macOS leaks check on the CLI validation process is a narrow smoke check. It cannot certify a long-running interactive editor or GPU workload as leak-free. GPU resources and font caches should be profiled with representative application data.

Use the [benchmark instructions](../comparisons/README.md) to reproduce the measured workloads. Keep the raw data and device details. Architecture targets remain engineering goals when measured timings exceed them.

## Local applications and profiling

On macOS, `python3 tools/macos-bundles.py` builds twenty-three applications and places ad-hoc signed bundles under `target/`. The bundles are for the build machine and have no Developer ID signature or Apple notarization. Widget Gallery's workspace tab lists files in the source checkout.

Use `cargo run --release --features profiling --example profile` for synchronized frame timing and the wgpu resource counters available on this adapter. Run `/usr/bin/time -l target/release/examples/profile` on macOS to record peak resident memory for the process. The optional `--timestamps` mode requests two device timestamps around the box render pass. Invalid or missing timestamp pairs prevent GPU-only percentiles from being reported. Metal on the test machine did not return reliable pairs, and HAL byte counters were unavailable. Only synchronized end-to-end CPU plus GPU frame times were used in the comparison.

The archive is prepared with `cargo package --workspace --exclude canto-cli --exclude canto-studio --exclude canto-mcp --exclude canto-3d --all-features --locked`. For registry publication, follow [the dependency graph](workspace.md) in ascending layer order, skipping private tools and canto-3d. Wait for each dependency version to resolve before publishing dependent packages. A release candidate is intended for evaluation and API feedback. The 1.0 stable milestone is open pending cross-platform runs and a public API compatibility review.


### Targeted Apple bundle checks

Run `python3 tools/macos-bundles.py --only canto-studio examples/curve_studio examples/viewport3d examples/compact examples/dock_windows` to build five locally signed bundles. The script verifies each signature. Run the Studio executable with `--snapshot target/studio-test.png` or pass a PNG path as the first argument to the Curve Studio and Basalt executables. Compare these against docs/studio.png, docs/curve-studio.png and docs/basalt.png respectively. The reference machine had zero changed pixels in all three at native size. Local signing does not provide notarization.

## Package audit

Use a fresh target directory per revision for the package command and its
audit. When several commits reuse a preview version, Cargo can otherwise
resolve sibling crates from an older local temporary registry cache.
The revision-specific target above keeps these checks separate. CI uses
a fresh runner. The report is under the selected target directory.

Run `python3 tools/audit-release.py` immediately after a clean `cargo package --workspace --exclude canto-cli --exclude canto-studio --exclude canto-mcp --exclude canto-3d --all-features --locked` from a Git checkout. The audit checks the current commit, paired license files and required runtime assets, then builds and runs a temporary downstream consumer with a single Canto dependency patched to the extracted workspace libraries. The consumer runs the mixer interaction script and checks the independent geometry and GPU backend APIs. A locked offline recheck follows. A successful run writes revision and SHA-256 values to `$CARGO_TARGET_DIR/package/verified.json`. This is a smoke test, not a compatibility guarantee for all public APIs. Nothing is uploaded or signed for distribution.
