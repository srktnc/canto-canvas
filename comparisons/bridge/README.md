# Retained bridge measurements

Run `cargo run --release --locked --manifest-path bindings/Cargo.toml --example session_bench`. The same one-button JSON component alternates a Boolean value on each iteration. One path creates a session and mounts the complete program each time. The other keeps the original component program and sends a set command. Both parse input JSON and serialize a response. Every response pair is asserted equal outside the timed region.

On Apple M4 Max, the median of [three p50s](session.csv) was 198.667 µs per mount and 77.042 µs per update. Each run uses 20 warmups and 120 recorded operations with alternating order. These are in-process Rust session calls. There is no drawing, process startup, language marshalling or clipboard activity in the timing. The demo does not measure a full application.
