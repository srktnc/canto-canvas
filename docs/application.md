# A local application

Run the [field journal](../examples/app/main.rs) from the checkout.

```sh
cargo run --example app
cargo test --example app
```

Choose **Read entry** to load the note from disk. Back and Forward navigate the journal. Bookmark and Undo change a separate editing history. EN / FR switches the controls between English and French. The journal text stays in its original language. Run with `cargo run --example app -- --settings journal.json` to persist the bookmark to a dedicated file. Without this option, edits stay in memory.

## Routes and local state

```rust
use canto_canvas::application::Router;

let mut router = Router::new([
    ("/", "shell"),
    ("/work", "list"),
    ("/work/:id", "detail"),
], "/")?;
router.navigate("/work/17")?;
let route = router.current();
assert_eq!(route.layouts, ["shell", "list"]);
assert_eq!(route.page, "detail");
assert_eq!(route.params["id"], "17");
```

Render the registered layouts from outermost to innermost around the selected page. The host controls how layouts compose and which state survives a route change. Patterns match whole paths in registration order. Put static alternatives before parameters. Ancestor patterns must use the same parameter names. Paths are local, with no query, fragment or URL decoding. Unknown routes return an error and leave the current page intact. Use `back` and `forward` to traverse up to 100 prior entries.

Use `History::new(initial, limit)` for undoable edits. Push one snapshot at the end of each gesture, then call `undo`, `redo` and `current`. A new edit after undo removes the old forward branch. Equal writes keep the branch.

## Plugins and lifetime

```rust
use canto_canvas::application::{Context, Messages};

let mut app = Context::default();
app.install(|cx| {
    let mut messages = Messages::new("en");
    messages.add("en", [("save", "Save")]);
    messages.add("fr", [("save", "Enregistrer")]);
    cx.provide(messages);
});
let page = app.child();
assert_eq!(page.get::<Messages>().unwrap().text("fr-CA", "save"), "Enregistrer");
```

An installer is a Rust function or closure. It runs immediately, once per call. Keep a component's effects in `cx.scope.keep(effect)` and release resources with `cx.scope.on_cleanup(callback)`. Dropping the context unsubscribes effects and runs cleanup in reverse registration order. Child contexts inherit typed services and can override them locally. Use a shared signal for mutable data. Message lookup tries the exact locale, its primary language, the default locale and finally the key.

## Loading and error fallback

```rust
use canto_canvas::application::Resource;

let mut note = Resource::<String>::default();
let reply = note.start();
std::thread::spawn(move || {
    let result = std::fs::read_to_string("note.txt").map_err(|e| e.to_string());
    reply.finish(result);
});
```

Start work when the page needs it. Move the one-shot reply into a worker or async task. Wake the host after finishing or poll on a deadline while loading, as the example does in `Scene::wake`. On the UI thread, call `note.poll()` before drawing. Subscribe with `note.subscribe` or choose the active branch directly.

```rust
let text = note.with(|state| state.render(
    || "Loading…".to_string(),
    |body| body.clone(),
    |_| "Unable to load this note. Try again.".to_string(),
));
```

Only the selected closure runs. Idle and loading share the placeholder. Failure is a typed result and the fallback is local to that resource. A new request or `cancel()` disconnects the previous reply. The worker itself remains host-owned. Dropping an unanswered reply returns the resource to idle on the next poll.

## Forms and settings

```rust
use canto_canvas::{application::validate_form, design::Rule};

let errors = validate_form([
    ("name", "", &[Rule::Required][..]),
    ("email", "invalid", &[Rule::Required, Rule::Email]),
]);
assert!(errors.contains_key("email"));
```

Render each error beside its field ID. Persist only validated settings. `load_settings::<T>(path)` uses Serde JSON and returns `T::default()` for a missing file. Report malformed data before saving over it. `save_settings(path, &value)` writes and syncs a sibling temporary file before renaming it into place. Choose an existing parent directory and a dedicated settings filename.

## Composing and reloading views

An included file can declare multiple slots. A caller supplies a named slot through a direct `Fill` child. Ordinary children fill the default slot. Unfilled slots can contain fallback markup. Caller styles continue to apply to supplied nodes. See [the card](../examples/app/card.ui) and [its caller](../examples/app/main.ui).

```xml
<Include src="card.ui">
    <Fill name="header"><Text>Journal</Text></Fill>
    <Text>Body</Text>
    <Fill name="footer"><Button id="back">Back</Button></Fill>
</Include>
```

Edit the journal's UI files or CSS while it runs. `LiveView::component` expands static includes and scoped styles on its polling deadline. Its validation callback can reject a replacement before the visible tree changes. Matching IDs and element types retain slider values, checked state, focus where enabled, scroll offsets and selections in unchanged text. Use the host model to reapply dynamic text after a swap. Pointer capture ends at replacement. For plain XML use `LiveView::new`.

### Two-way bindings in compiled views

The [build-time compiler](components.md) generates typed control bindings for sliders and toggle buttons.

```xml
<Component>
    <Prop name="gain" type="f32"/>
    <Prop name="mute" type="bool"/>
    <Box>
        <Slider id="level" bind-value="gain"/>
        <Button id="toggle" bind-checked="mute">Mute</Button>
    </Box>
</Component>
```

`render(&props)` initializes both controls. Forward each retained UI action to the generated module, here named `panel`.

```rust
if panel::update(&mut props, &action) {
    panel::sync(&props, &mut ui);
}
```

`update` writes the slider's normalized value or toggles the button's Boolean. `sync` updates bound controls in place, keeping drag capture intact. Also call it after changing props in Rust. Explicit events such as `on-slide` still reach the generated `event` adapter. Re-render for text interpolation or structural changes. Generated Rust, typed props, event adapters and control bindings require rebuilding. The journal's static live view routes actions in Rust by ID.
