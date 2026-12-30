# CSS 3 development probes

Each phase runs `cargo run --locked -p canto-canvas --example style_sweep` in
a debug build on Apple M4 Max. The CPU workload changes class and inline
styles in a 1,000-node tree. Timings cover rematching and layout over 120
samples after 20 warmups. Independent builds share this host. These probes
provide a regression signal for common style paths. The targeted layout
and CSS tests cover the new features separately.
