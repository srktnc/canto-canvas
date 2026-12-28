# Component costs

Run `cargo build --release --locked --example component_bench` on 6e06376 and the optimized revision. Retain the binaries and alternate their order for six rounds. Each case includes validating data and constructing a UI with 101 CSS rules, 20 warmups and 120 timed samples. No initial program construction, layout, draw, presentation or destruction is timed. [Raw measurements](paired.csv) on M4 Max.

| Rows | Before p50 µs | Cached selector matches p50 µs |
| ---: | ---: | ---: |
| 1 | 130.63 | 69.77 |
| 100 | 319.90 | 168.00 |
| 1,000 | 2,080.29 | 1,116.31 |

The numbers are medians of six p50s. The cache trades up-front setup and retained memory for cheaper later snapshots. XML and CSS parsing still occur at snapshot time.

Run `uv run --no-project --with tiktoken==0.12.0 comparisons/components/count.py` for [input token counts](tokens.csv) with o200k_base. Both cases replace only the prop declaration block. The reduction is specific to these files and tokenizer. It does not measure correctness or model preference.
