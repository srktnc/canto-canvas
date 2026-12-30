# RJX native component compiler

Generate Rust or validate a component without running user code from the workspace root.

```sh
cargo run -p canto-cli --bin canto -- rjx crates/language/canto-rjx/Counter.rjx
cargo run -p canto-cli --bin canto -- check crates/language/canto-rjx/Counter.rjx --json
cargo test -p canto-cli --test rjx
```

[Counter.rjx](Counter.rjx) compiles to a native Canto view. Each `Props::default()` owns independent state. Pass the props to `render`, call `dispatch(&mut props, &action)` once on an input event and call `reconcile(&props, Some(&previous_ui))` after a change. The generated counter test compiles its fixture, verifies generator parity and exercises two increments, two renders, reset and toggle. A component with only named events uses the existing `event` API. An uppercase handler such as `@click={Save}` emits a host event.

## Supported subset

- Scalar `prop` and `state` fields use String, i32, u32, usize, f32 and bool. State needs a literal initializer. String defaults support plain quoted text without escapes or semicolons.
- A text binding can read a field, use `self.count`, combine one numeric field and a compatible field or literal with +, - or *, or call String's to_uppercase(), to_lowercase() or len(). Rust's string length counts UTF-8 bytes. The frontend accepts only this limited grammar.
- `if visible { <span>Ready</span> } else { <span>Waiting</span> }` and negated boolean fields are supported within an element. Use a container for nested blocks.
- `prop items: Vec<String>;` supports `<ul>for item in &items { <li key={item}><span>{item}</span></li> }</ul>`. Native key validation rejects duplicates during rendering.
- `compiler::compile_rjx_components` accepts an in-memory map keyed by component name. Child components use direct props, for example `<Card label={title} prefix="top"/>`. Pass distinct lowercase identifier prefixes for repeated child IDs. Child state, computed child expressions and slot content are unsupported.
- Buttons accept `@click={count += 1}`, literal assignments, boolean toggles, or a named `fn reset(&mut self)` containing state assignments. No arbitrary Rust, closures, embedded calls or nested statement blocks are evaluated. Use explicit IDs when stable event identity matters.
- Pass an explicit CSS path after the input to `canto rjx VIEW.rjx BASE.css`, or call `compiler::compile_rjx_styled`. External styles precede inline overrides within the same scope. Use canonical Canto tags in CSS. No stylesheet paths are inferred from untrusted source.
- `live::LiveRjx` polls explicit source and stylesheet paths and calls a host-supplied installation callback after successful code generation. Failed saves or rejected installations retry. The host owns native compilation and replacement. This does not dynamically execute generated Rust.
- The language server validates .rjx buffers and offers field completion, hover and definitions. Compiler diagnostics point to the document start when the backend lacks a source span. `check FILE.rjx --json` emits structured validation results with hints and returns nonzero on failure.

The current grammar supports one component per file. The underlying UI markup, event and CSS restrictions still apply. `canto_rjx::lower` is an intermediate XML representation. Use `compile_rjx` for emitted state defaults, expressions and handlers.
