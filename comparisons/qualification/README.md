# Release probes

Baseline binaries from 41b376c, Apple M4 Max, Metal, rustc 1.100.1. Build with
`cargo build --release --locked -p canto-canvas --example render_sweep --example dynamic_bench --example style_sweep --example document_bench`
and run `python3 comparisons/qualification/sample.py target/release/examples LABEL` on macOS.
Each of three rounds starts a fresh process per probe. Peak RSS repeats across
cases in a process. Do not sum it or interpret it as VRAM. Render and editor
frames include a completion fence. Other cases are CPU only. Use interleaved
pairs for change attribution.
