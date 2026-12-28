# Slint offscreen Metal adapter

Slint 1.19.1 uses its Skia renderer on a custom RGBA8 Metal surface backed by Skia Ganesh 0.157.0. A declarative component repeats rectangles and moves the parent or individual rows from a phase property. Each timed frame updates phase, calls render with partial updates disabled, and waits for flush and submit. Pixel checks read the actual target outside timing.

Run on Apple silicon from the root:

```sh
CARGO_TARGET_DIR="$PWD/target" cargo build --release --locked --manifest-path comparisons/slint/Cargo.toml
for i in 1 2 3; do target/release/canto-slint-bench > "comparisons/lead/slint-$i.csv"; done
```

This comparison is an independent executable with pinned internal Slint APIs. No Slint dependency is included in the library.
