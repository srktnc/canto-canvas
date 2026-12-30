# Canto RJX markup preview

From the workspace root run `cargo run -p canto-cli --bin canto -- rjx crates/language/canto-rjx/Welcome.rjx` to write generated Rust to stdout. The same compilation is available through `canto_canvas::compiler::compile_rjx(source)`.

One named component accepts required scalar props, one XML-compatible view and an optional scoped style block. Use quoted XML attributes, Canto event names and class selectors. The div, main, section, span, h1 and button aliases become native Canto tags. Expressions inside text use ordinary Canto prop bindings.

This preview does not execute embedded Rust. State declarations, defaults, functions, custom components, unquoted expression attributes, @click, control-flow blocks and external styles are outside the grammar.
