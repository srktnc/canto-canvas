# Measured renderer comparisons

Apple M4 Max, Metal, 1280 × 800 offscreen at 1×. Release builds. The [full table](summary.csv) includes 100 and 1,000 rounded tiles. Each cell below is the median of three p50 wall times in ms for 1,000 tiles. Each run forces 120 frames after 20 warmups and waits for GPU completion. Presentation, startup, and a full application layout are outside the comparison. Static resubmits, Group translates together, Tiles moves alternating instances in opposite directions by index parity.

| Path | Static | Group | Tiles |
| --- | ---: | ---: | ---: |
| Canto UI | 0.172 | 0.213 | 0.314 |
| Canto immediate canvas | 1.593 | 1.609 | 1.612 |
| Canto vector | 1.720 | 1.737 | 1.817 |
| GPUI | 0.160 | 0.159 | 0.159 |
| Qt Quick | 0.159 | 0.144 | 0.671 |
| Rasterizer | 0.252 | 0.251 | 0.255 |
| Skia Graphite | 0.442 | 0.457 | 0.457 |
| Vello GPU | 0.806 | 0.807 | 0.842 |
| egui | 0.777 | 0.807 | 0.791 |
| Slint | 0.939 | 0.952 | 0.995 |

The Rust harness rotates six paths per frame. GPUI, Qt Quick and Rasterizer rotate process order. Slint runs separately. The adapters use different scene construction and retention strategies. GPUI measures its renderer, Rasterizer uses its upstream encoder, and Slint includes declarative updates. Endpoint tests sample geometry, coverage and color. Antialiasing can differ. These are workload observations, with no global winner.

[Readback](readback.csv) includes a CPU RGBA copy on both sides. Flutter 3.27.4 uses a release macOS runner and Picture.toImage followed by toByteData. For 1,000 moving tiles Canto measured 0.580 ms and Flutter 2.175 ms. Compare only within this separate experiment.

## Application and resource checks

[Application runs](applications.csv) measure Canto alone. Median p50 values were 0.863 ms for scrolling a virtual list of 100,000 rows, 1.985 ms for Workbench and 1.998 ms for Studio including completion. Studio traces 60 frames per run. The [pressure test](pressure.csv) instead lays out 100,000 visible boxes. Three alternating pairs compare 8b854ae and d060f39. CPU instance array capacity fell from 9,437,184 to 1,179,648 bytes while GPU instance storage stayed at 9,437,184 bytes. Process peak RSS remained around 1 GB. Precompiled GPU keyframes support a limited set of transforms and paints and skip normal UI event processing. Their timings should stay separate from general CSS updates.

[Filtered cache](energy.csv) compares 1febdb4 and 06c00b5 using four alternating pairs of 600 requests with ten changes. Submissions fell from 600 to ten. Median elapsed time fell from 238.85 to 10.82 ms. The macOS process energy counter is an OS estimate, unsuitable for total device power or battery projections. External image resources still force refresh.

## Backend decision

[Six alternating pairs](rhi.csv) with one draw of 1,000 instances, 72 bytes each. Both paths clear black and wait after every submission. Nine full RGBA snapshots per pair must match exactly, including a repeated state and movement. Validation runs during warmup. This workload has different motion from the cross-library test.

| p50 ms | Static | Group | Tiles |
| --- | ---: | ---: | ---: |
| wgpu 31 on Metal | 0.150 | 0.174 | 0.179 |
| Direct Metal | 0.145 | 0.112 | 0.111 |

Keep wgpu in production. The Metal experiment writes directly to shared memory and uses inline translation bytes. The 0.068 ms moving-tile gap includes these differences and does not isolate Rust, validation or driver overhead. Reconsider a second backend after testing mixed text, clipping and effects on multiple devices including presentation. Native Vulkan and DX12 implementations remain conditional on those results.

## Reproduction

Run from the repository root on Apple silicon with Xcode, Rust, Python with Pillow, uv and Flutter on PATH. Commands overwrite local result files. For the historical comparisons use the corresponding source revisions. Rebuilding current HEAD measures subsequent changes.

```sh
export CARGO_TARGET_DIR="$PWD/target"
mkdir -p target/sprint
git clone https://github.com/mindbrix/Rasterizer.git target/Rasterizer
git -C target/Rasterizer checkout --detach 2be4bc165fb9b04cfc4f8d792ba3b5e071bda3e3
python3 comparisons/rasterizer/build.py
cargo build --release --locked --manifest-path comparisons/egui/Cargo.toml --features skia,vello
cargo build --release --locked --manifest-path comparisons/gpui/Cargo.toml
cargo build --release --locked --manifest-path comparisons/slint/Cargo.toml
sh comparisons/flutter/build.sh
cargo build --release --locked --features desktop --bin canto-studio --example list --example workbench --example rhi_probe
clang++ -std=c++17 -fobjc-arc -O3 comparisons/metal/tiles.mm -framework Metal -framework Foundation -o target/sprint/metal
for i in 1 2 3; do
  target/release/canto-egui-comparison >comparisons/lead/rust-$i.csv
  target/release/canto-slint-bench >comparisons/lead/slint-$i.csv
done
sh comparisons/lead/native.sh
python3 comparisons/flutter/run.py
python3 comparisons/lead/report.py
python3 comparisons/lead/applications.py
python3 comparisons/lead/rhi.py
```

For each pressure and energy revision above, build the corresponding release example (pressure or cache_energy) in a detached checkout. Copy each binary to target/sprint in the reporting checkout as before-pressure, after-pressure, before-energy or after-energy. Compile the counter with `cc -O2 comparisons/lead/energy.c -o target/sprint/energy` and run pressure.py and energy.py in comparisons/lead from the repository root.

Run `cargo run --release --locked --example rhi_probe -- vulkan` on Linux or use `dx12` on Windows. These select wgpu backends explicitly. Record the actual adapter. CI checks software Vulkan for correctness only. Neither hardware result is available in this dataset.
