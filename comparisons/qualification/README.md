# Release probes

Baseline binaries from 41b376c, Apple M4 Max, Metal, rustc 1.100.1. Build with
`cargo build --release --locked -p canto-canvas --example render_sweep --example dynamic_bench --example style_sweep --example document_bench`
and run `python3 comparisons/qualification/sample.py target/release/examples LABEL` on macOS.
Each of three rounds starts a fresh process per probe. Peak RSS repeats across
cases in a process. Do not sum it or interpret it as VRAM. Render and editor
frames include a completion fence. Other cases are CPU only. Use interleaved
pairs for change attribution.

## Window presentation

Run `cargo run -p canto-canvas --locked --release --example present_probe`.
The [default](native.csv) injects a button action after surface acquisition.
Use `-- --live` to time the first native event delivered to the scene for each
update during 15 seconds. The [fenced run](fenced.csv) adds `-- --fence` to wait
for completion before present. It deliberately changes scheduling. After 20
warmups, median/p95 injection to queue return were 293/395 µs without a fence
and 1104/2016 µs with it. Neither measures physical input or monitor scanout.
CPU includes submission. Fence time includes host scheduling. The isolated
box probe (`--features profiling --example profile -- --timestamps`) returned
79 valid pairs out of 120 on Metal, insufficient for GPU percentiles.

## Editor resource cycling

Run `cargo build --release --locked -p canto-canvas --features profiling --example editor_soak`
and `/usr/bin/time -l target/release/examples/editor_soak 60`. In the
[60-cycle sample](soak.csv) four 10,000-line editors scroll and edit together
for 120 frames, then two empty frames allow recycling. The process reached
85,884,928 bytes peak RSS. After each drop the backend reported 8 buffers
and 2 textures. Known editor RGBA8 storage totals 3,932,160 bytes while
active. This excludes driver allocations and other textures. Rust allocator
calls include all threads and default reallocations. These counters do not
estimate total VRAM or rule out long-term leaks.
