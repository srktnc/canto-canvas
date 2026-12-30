# RJX compiler and authoring samples

Run `cargo run --release --locked -p canto-rjx --example lower_bench -- PHASE` for the [compiler probe](compiler.csv). The fixed Welcome example measures 500 calls after 100 warmups on Apple silicon. It covers the common frontend with a pass-through CSS backend. It excludes native layout, rustc and LSP work. Builds shared the host with other processes. Results are regression samples only.

Run `uv run --no-project --with tiktoken==0.12.0 comparisons/rjx2/tokens.py` for [input and generated token counts](tokens.csv) using o200k_base. Both inputs have generated Rust parity checks and interaction tests under `cargo test -p canto-cli --test rjx`. These counts describe the source budget of two checked-in examples. They do not measure tokens spent by a model, model correctness, or independently handwritten Rust.
