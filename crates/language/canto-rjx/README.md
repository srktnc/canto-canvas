# RJX native component compiler

Generate Rust or validate a component without running user code from the workspace root.

```sh
cargo run -p canto-cli --bin canto -- rjx crates/language/canto-rjx/Counter.rjx
cargo run -p canto-cli --bin canto -- check crates/language/canto-rjx/Counter.rjx --json
cargo test -p canto-cli --test rjx
```

[Counter.rjx](Counter.rjx) compiles to a native Canto view. Each `Props::default()` owns independent state. Pass the props to `render`, call `dispatch(&mut props, &action)` once on an input event and call `reconcile(&props, Some(&previous_ui))` after a change. The generated counter test compiles its fixture, verifies generator parity and exercises two increments, two renders, reset and toggle. A component with only named events uses the existing `event` API. An uppercase handler such as `@click={Save}` emits a host event.

## Typed components

See [Inbox.rjx](Inbox.rjx) for a tested component with a message list, asynchronous data, slider and toggle. The header order is types, fields, computed declarations, methods, view and optional scoped style.

- Declare scalar `prop` and `state` fields as String, i32, u32, usize, f32 or bool. State needs a literal initializer. String defaults use double quotes without escapes or semicolons.
- Declare flat records with scalar members, for example `struct Message { id: String, subject: String }`. Unit enums derive Default using their first variant and display the variant name. Pass records and enums as host props. Lists accept Vec<String> or Vec of a declared record. Use `for entry in &messages { <li key={entry.id}><span>{entry.subject}</span></li> }` inside a container. Record keys must be String. Rendering rejects duplicate identities.
- Text bindings support scalar fields, record fields, grouped +, - and * arithmetic, comparisons and String methods to_uppercase(), to_lowercase(), len() and is_empty(). Numeric fields in a binary expression must have matching types. Use XML entities for angle brackets inside view text. Expressions are bounded to 4 KiB and 32 levels of nesting.
- `computed total = (count + 2) * 3;` defines a read-only local evaluated once per reconciliation. Reference earlier fields and computed values. Use `if visible { <span>Ready</span> } else { <span>Waiting</span> }` for boolean fields and computed conditions.
- Use `<Slider id="gain" bind:value={gain}/>` with f32 state or `<button id="mute" bind:checked={mute}>Mute</button>` with bool state. Call generated update for binding-only views. Where @click assignments generate dispatch, call dispatch once per action. It also routes update. Buttons accept `@click={count += 1}`, literal assignments, toggles, or a named `fn reset(&mut self)` containing state assignments. Uppercase handlers yield host events.
- Lifecycle hooks use `fn on_mount(&mut self)` and `fn on_unmount(&mut self)`. Keep one generated Lifecycle alongside each Props. Explicitly invoke mount before rendering and unmount when the host removes that instance. Repeated calls for the current phase do nothing.
- `resource messages: Vec<Message>;` generates Resources, messages_loading and messages_error. Call start_messages with mutable props and move its reply into a worker or async task. Finish with Ok(messages) or Err(message), poll on the host and reconcile on change. Starting a replacement or calling cancel_messages makes old replies ineffective. No worker is spawned automatically.
- Pass an in-memory library to `compiler::compile_rjx_components`. Child components can receive direct props and prefixed IDs. Children of `<Card>` project into `<Slot/>`. Named `<Fill name="label">` children replace `<Slot name="label">` fallback content. Child state, computed child expressions and independent child lifecycle hooks are unsupported.
- Pass a CSS path after the input to `canto rjx VIEW.rjx BASE.css`, or call `compiler::compile_rjx_styled`. External styles precede inline overrides. Use canonical Canto tags in CSS.
- `live::LiveRjx::library` watches explicit paths for a component set. Its poll callback receives generated Rust for the composed root. Failed saves or rejected updates retry. The host handles native compilation and replacement.
- LSP completion, hover and definitions cover fields, types, computed values and methods. Missing direct bindings point to the corresponding UTF-16 span. Other errors may point to document start. `check FILE.rjx --json` returns structured diagnostics.

The grammar supports one component per file and a checked subset of Rust expressions. General Rust blocks, generic type parameters, arbitrary closures and dynamic code loading are outside this grammar. Use compile_rjx for complete code generation. Lowered XML is an intermediate representation.

See [compiler and authoring measurements](../../../comparisons/rjx2/README.md).
