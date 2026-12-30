# CSS migration measurements

Each phase runs `cargo run --locked -p canto-canvas --example style_sweep` in
the debug profile. The 1,000-node CPU probe exercises class and inline
changes, measuring 120 iterations after 20 warmups. Measurements include
the cost of style matching and incremental layout. They share the machine
with other builds, so use the CSVs as smoke measurements only. Regression
coverage for the new paths lives in [css_next.rs](../../tests/css_next.rs).
