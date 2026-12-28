# Consecutive blur measurements

Build `cargo build --release --locked --example filter_bench` at a4013c0 and at phase 91. Retain both binaries. Run each once per round for six rounds, reversing order each time. The example draws a striped panel to a 640×400 target with 20 warmup frames and 120 timed frames per row, including GPU completion, excluding presentation. [Raw data](paired.csv) on Apple M4 Max, Metal.

| CSS filter | Before median p50 µs | After median p50 µs |
| --- | ---: | ---: |
| blur(5px) | 390.23 | 383.57 |
| blur(3px) blur(4px) | 460.19 | 382.34 |
| blur(3px) contrast(120%) blur(4px) | 463.08 | 454.98 |

Gaussian variance addition applies to adjacent blurs only. Finite kernels, intermediate quantization and edge handling can produce slightly different pixels. This benchmark measures frame time, not pixel identity.
