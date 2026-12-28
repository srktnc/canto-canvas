# Studio measurements

Run `cargo run --release --locked --example easing_bench`. Each run first checks equality at 301 progress values for each of four curves. It then compares 128 samples per batch in alternating order, discarding 20 warmups and measuring 120 batches. [Three paired runs](easing.csv) on Apple M4 Max gave median p50 times of 65.375 µs for formatting CSS and constructing temporary timelines and 15.334 µs for direct numeric sampling. The benchmark excludes layout and rendering.

Run `cargo run --release --locked --features desktop --bin canto-studio -- --trace target/studio-trace.json` for a separate end-to-end offscreen measurement. Studio retains the latest 60 of 70 frames. CPU draw time ends before the inspector is drawn. Fenced duration includes the overlay, command submission and waiting for outstanding GPU work, excluding presentation. It is neither isolated GPU time nor input latency.
