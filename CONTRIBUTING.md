# Contributing to Canto Canvas

Start with [the quickstart](README.md#run-from-source). For a bug, include the smallest failing Rust, UI or CSS snippet, your OS, GPU backend and the output of `rustc -V`. Remove tokens, private paths and sensitive content from logs and images.

## Before opening a pull request

1. Work on a focused branch. Add a regression test or a reproducible visual example.
2. Run the checks below. Mention unavailable backends or platforms in the pull request.
3. Update the relevant guide and the [CSS matrix](CSS_SUPPORT.md) when behavior changes. Update the LSP property catalog and tests together.
4. For rendering changes, compare the same scenes and provide device details, p50 and p95. See [methodology](comparisons/README.md).

```sh
cargo fmt --all --check
cargo clippy --workspace --locked --all-features --all-targets -- -D warnings
cargo test --workspace --locked --all-features --all-targets
```

GPU and screenshot checks are listed in [release verification](docs/release.md). Only add work you are entitled to contribute under the project's MIT OR Apache-2.0 terms. Preserve separate font and asset licenses.
