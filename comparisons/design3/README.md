# Native shadcn checks

347–355 run `cargo run --release -p canto-shadcn --example primitives` with
20 warmup iterations and 300 timed tasks. Each stage adds a task. These numbers
measure native state or markup construction on an Apple M4 Max, separate from
layout and rendering. Measurements overlapped other development builds.

356 runs `cargo run --release --example shadcn -- --bench` with 20 warmups
and 100 native UI construction and layout samples. Use `--snapshot planner.png`
in place of `--bench` to capture the interactive sample at 960 × 640. Add
`--dark` to verify the dark palette. AccessKit roles and selected states are
covered by `cargo test --features desktop --test shadcn`.
