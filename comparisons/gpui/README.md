# GPUI headless Metal workload

From the repository root on macOS:

```sh
mkdir -p target/sprint
CARGO_TARGET_DIR="$PWD/target" cargo build --release --locked --manifest-path comparisons/gpui/Cargo.toml
target/release/canto-gpui-bench
python3 comparisons/lead/endpoints.py gpui
```

The official GPUI 0.3.0 Apple backend uses runtime shaders. Each frame includes clearing and populating the primitive scene, finishing the scene, rendering and draining pending command buffers with take_gpu_stats. The renderer reuses an offscreen BGRA8 target. Endpoint validation uses the same scene through the separate image readback method. This measures the public primitive API without a GPUI application layout pass or window.
