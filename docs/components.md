# Reactive components and the Canto CLI

![Generated counter project rendered by the GPU](counter-preview.png)

## Start with a working app

From a checkout, install the local CLI and create a new project in an unused directory.

```sh
cargo install --path tools/canto-cli --locked
canto new counter
cd counter
canto check
canto test
canto preview preview.png
canto dev
```

A local Git checkout supplies a path dependency and a seed lockfile for offline development. Set `CANTO_PATH` to an engine checkout to override discovery. An installation from a packaged crate defaults to its exact registry version. That version must be published before registry resolution can work. For a shared project, replace any machine-specific path with a portable relative path or a published dependency.

| Command | Result |
| --- | --- |
| `canto new NAME` | Creates [a starter](../tools/canto-cli/src/templates) with a typed counter, test and build script. Existing directories are left untouched. |
| `canto check [VIEW.ui STYLE.css]` | Validates both files and nested includes, defaulting to `app.ui` and `style.css`. |
| `canto compile VIEW.ui STYLE.css OUTPUT.rs` | Writes generated Rust, preserving an existing non-generated file. |
| `canto dev` | Builds the project, runs it and rebuilds after source changes. Closing the app ends the loop. |
| `canto build`, `canto test` | Runs the release build or the Cargo test suite in the current project. |
| `canto preview [OUTPUT.png]` | Runs the starter's offscreen GPU renderer. Defaults to `preview.png`. |
| `canto inspect` | Opens the starter's layout and motion inspector. Press I to toggle it. |
| `canto lsp` | Speaks framed JSON-RPC over stdio. See [VS Code setup](../editors/vscode/README.md). |

For a second starter, run `canto new mixer --template controls --theme light`. Both `counter` and `controls` support `dark` and `light`. The default is the dark counter. The controls model handles a two-way slider, toggle button and reset action. In either project, edit `src/model.rs` for events and `src/main.rs` for the window and inspector.

Run `canto component panel.ui` to create a reusable panel with a title slot and a default body. The command leaves existing files untouched. Use `<Include src="panel.ui"/>` to insert it in your view. See the [application guide](application.md) for named fills and the generated two-way binding API. The [editor guide](../editors/vscode/README.md) covers local VSIX packaging and JetBrains TextMate setup.

The CLI expects a single-binary project. The generated app implements `--snapshot` and `--inspect`. Keep these entry points if you replace the starter. In dev mode changes to UI, CSS, Rust or TOML files under the project trigger a rebuild. The previous app remains available after a build error. A successful rebuild restarts the app and resets its in-memory state. For state-preserving edits on a runtime-parsed view, see [LiveView](../crates/ui/canto-ui/src/live.rs).

## Build-time views

The starter calls [compile_to](../crates/ui/canto-ui/src/compiler.rs) in [build.rs](../tools/canto-cli/src/templates/build.rs.in). Both the application and build script depend on the same Canto version. Rust compiles the generated source with the rest of the app.

```xml
<Component name="Counter">
    <Prop name="count" type="i32"/>
    <Window>
        <Text id="value">{count}</Text>
        <Button id="add" on-click="Add">Add one</Button>
    </Window>
</Component>
```

```rust
mod counter {
    include!(concat!(env!("OUT_DIR"), "/view.rs"));
}

let mut ui = counter::render(&counter::Props { count: 42 })?;
ui.try_layout(800., 600.)?;
```

Each generated module defines a typed `Props` struct, `Event` enum, `render` constructor and `event` adapter for `Action`. Match `counter::Event::Add` in Rust. A slider with `on-slide="Gain"` produces `Event::Gain(f32)`. The XML compiler rejects invalid event names, mismatched event types, missing data bindings, duplicate IDs and cyclic includes.

The generated Rust constructs the element tree directly. It stores static CSS selector matches per node. CSS values still resolve at mount and on responsive updates. Text substitutions are plain Rust values and cannot introduce markup. Build-time validation checks 360 × 800, 768 × 1024, 1160 × 740 and 1920 × 1080. See the [component language](ui-language.md) for real-data checks, compact props and interpreted rendering. Use `try_layout` to exercise other sizes.

### Reusable fragments

```xml
<Component>
    <Prop name="show" type="bool"/>
    <Prop name="names" type="Vec&lt;String&gt;"/>
    <Window>
        <Include src="panel.ui">
            <Text if="show" each="name in names">{name}</Text>
        </Include>
    </Window>
</Component>
```

The imported `panel.ui` can provide a default slot and named slots. Slot contents keep the caller's styling scope.

```xml
<Component>
    <Style>.panel { padding: 20px; gap: 8px; }</Style>
    <Box class="panel">
        <Text>Members</Text>
        <Slot><Text>No content supplied</Text></Slot>
    </Box>
</Component>
```

Supported props are `String`, `i32`, `u32`, `usize`, `f32`, `bool` and `Vec<String>`. For lists of typed objects use [row fields](ui-language.md#typed-row-lists) on a standalone Prop. Escape angle brackets in XML attributes. Included fragments share the component's prop namespace. Use simple prop names in text, `bind-value` on a Slider and `bind-checked` on a Button. Other dynamic attributes and arbitrary Rust expressions are unsupported. Avoid sibling or position-dependent selectors with conditional or repeated nodes. Scoped styles take ordinary rules. Put at-rules in the global stylesheet.

## Reactive conditions and keyed lists

The compiler emits both `render(&props)` for snapshots and `reconcile(&props, previous)` for mounted views. Give each loop a key when its body contains IDs or interactive controls. The key is the current string item or a String field from a typed row. It must be unique and nonblank within its list. Unkeyed loops still accept duplicate values and require ID-free bodies.

```xml
<Component>
    <Prop name="visible" type="bool"/>
    <Prop name="rows" type="Vec&lt;String&gt;"/>
    <Window>
        <Box if="visible">
            <Button each="row in rows" key="row" id="pick" on-click="Pick">{row}</Button>
        </Box>
    </Window>
</Component>
```

Compile the XML as the `list` module using the build script above. Mount outside a signal batch. The closure reads the latest props, and the app reconciles changes before layout.

```rust
use canto_canvas::{compiler::row_id, prelude::*};

let props = signal(list::Props {
    rows: vec!["Alice".into(), "Sam".into()],
    visible: true,
});
let reader = props.clone();
let mut view = App::reactive(move || reader.get(), list::reconcile).build()?;
let sam = row_id("pick", &["Sam"]);
view.events.focus(&mut view.ui, &sam);
props.update(|p| p.rows.reverse());
view.try_sync()?;
assert_eq!(view.ui.focused_id(), Some(sam.as_str()));
```

Use `row_id("pick", &[outer, inner])` for nested loops. In a root listener, `row_keys(&event.target, "pick")` from `canto_canvas::compiler` returns the path, including keys with spaces, punctuation or Unicode. The compiler reserves the `@` prefix for generated IDs in keyed views. Changing a string key creates a new row. Use keyed click and slide events for per-row edits. Bind a keyed Button or Slider to a [typed row field](ui-language.md#editing-a-row) for two-way edits. Shared scalar props cannot be written from repeated rows.

Reconciliation constructs a candidate tree and restores named controls by ID and tag. Focus, scroll position, checked state, slider values and unchanged text selections follow surviving controls. Generated two-way bindings then apply current props. Structural updates can rebuild layout and restart animations. For frequent text-only changes, use `bind_text` on a mounted view. See the [executable list checks](../tests/keyed_xml.rs) and [component lifecycle](runtime.md#components).

## Local reactive state

```rust
use canto_canvas::reactive::{batch, computed, effect, signal, Scope};

let count = signal(0);
let doubled = computed({
    let count = count.clone();
    move || count.get() * 2
});
let mut scope = Scope::default();
scope.keep(effect(move || println!("{}", doubled.get())));
batch(|| {
    count.set(1);
    count.update(|n| *n += 1);
});
```

The effect sees 0 and then 4. Dependencies follow the reads made on each run. Computed values are lazy and should be pure. `untracked` temporarily disables tracking. Equal writes do not issue notifications. Keep the effect handle alive or add it to a scope. Dropping a scope detaches its subscriptions and runs its cleanup callbacks in reverse order.

```rust
use std::{cell::RefCell, rc::Rc};
let view = Rc::new(RefCell::new(ui));
let _binding = count.bind_text(&view, "value")?;
count.set(5);
```

Drop any outstanding view borrow before writing to a bound signal. The binding calls `Ui::set_text`, so request a redraw after updating the model. See the [generated app's event routing](../tools/canto-cli/src/templates/counter.rs.in).

Signals belong to one UI thread. For async work use `let (sender, inbox) = canto_canvas::reactive::inbox(initial)`. Send results from a worker and wake the host window. On the UI thread, `inbox.drain()` publishes the newest queued result to `inbox.value`. The engine starts no executor or worker of its own.

## Inspect and preview without building the application

Run the following from the checkout with a current canto binary. The CLI loads trusted local XML, CSS and includes. It does not build or execute project Rust. Pass real JSON data matching the component's schema. With no props file the CLI supplies an empty object.

```sh
canto schema
canto schema tests/inline/view.ui tests/inline/view.css
canto check tests/inline/view.ui tests/inline/view.css --json
canto tree tests/inline/view.ui tests/inline/view.css --props tests/inline/data.json --size 320x180
canto open tests/inline/view.ui tests/inline/view.css --props tests/inline/data.json
canto snapshot tests/inline/view.ui tests/inline/view.css target/rows.png --props tests/inline/data.json --size 320x180
```

The global catalog lists built-in tags, attributes, presets, control bindings, events and CSS property names. Custom tags are allowed. A component schema describes the input object using JSON Schema draft 2020-12. Runtime validation also checks Rust numeric representations.

Tree output contains the expanded preorder index, parent index, tag, final ID, text, control state, logical bounds and resolved declarations. Open wires up native two-way bindings. Named application callbacks, custom Canvas drawing and application-owned assets require the host. Snapshot draws at time zero at 1× scale, writing a new PNG. View sizes default to 1160×740 and are limited to 8192 per axis and 16,777,216 pixels in total. These commands load one revision per invocation.

JSON check reports errors on stdout and exits unsuccessfully on invalid input. Use `canto fix app.ui style.css --out repaired.css` to write a separate candidate. Automatic correction handles a unique one-character edit or adjacent transposition in a CSS declaration name. It skips custom properties, never edits the source file, and validates the candidate with the original component before writing. Inspect the diff before adopting a correction. The check does not guarantee that every unmatched CSS rule is valid.

For a fixed-rate [animated PNG](ui-language.md#animated-png-export), use `canto animate` with `--frames` and `--fps`.

## Automated interaction and visual comparison

Use `canto recipe` to list built-in examples. `canto recipe mixer` emits XML, CSS, props and a replay script as JSON. For the checked-in mixer run:

```sh
canto interact recipes/mixer/view.ui recipes/mixer/view.css recipes/mixer/steps.json --props recipes/mixer/view.props.json --size 420x360
canto compare reference.png actual.png --tolerance 4 --max-changed 10 --diff changes.png
```

Interact accepts an array of 1–256 steps. Each step has an op. Click and focus take a control id. Slide takes id and value in [0,1]. Key accepts a key name and optional shift. Expect takes id and one or more of text, checked, value, focused and exists. Spell op values in lowercase. See [mixer](../recipes/mixer/steps.json), [queue](../recipes/queue/steps.json) [settings](../recipes/settings/steps.json) and [library](../recipes/library/steps.json). Named callbacks are reported but application Rust is never invoked. Binding updates render a new snapshot with preserved state. Failed assertions stop execution without rolling back earlier interactions.

Compare requires matching PNG dimensions. A pixel counts when the largest absolute RGBA channel difference exceeds tolerance. The JSON bounds are x, y, width and height in pixels. Diff writes a new transparent PNG with changed pixels highlighted. An exceeded budget returns a failing exit status. Use identical font availability, scale, dimensions and animation time for reproducible baselines.

Use `canto docs quick` for the [short guide](../llms.txt) and `canto docs all > llms-full.txt` to regenerate the combined CLI, language and vocabulary reference after building the command-line tool.

## Local component registry

Store self-contained, trusted component sources and stylesheet pairs on disk. A package name starts with a lowercase ASCII letter and contains lowercase letters, digits or hyphens. Versions are three decimal integers without leading zeros. Installations pin an exact name and version.

```sh
canto registry add target/components mixer@1.0.0 recipes/mixer/view.ui recipes/mixer/view.css
canto registry list target/components
canto registry install target/components mixer@1.0.0 target/installed-mixer
canto interact target/installed-mixer/view.ui target/installed-mixer/view.css recipes/mixer/steps.json --props recipes/mixer/view.props.json
```

Add and install both validate the component and refuse to overwrite an existing entry or destination. Installed folders contain view.ui, view.css, props.schema.json and canto.lock. A catalog entry contains source data only. No install hooks, URL fetches or dependency resolution. Includes must be flattened before adding. The local pin records the version, not an authenticity guarantee.

### Watch a running preview

Run `canto open view.ui view.css --watch --props data.json` to poll the UI,
nested includes and stylesheet every 300 ms in the window event loop. The JSON
file seeds the model once. Two-way bindings update that model as you interact.
Invalid saves leave the working component mounted. Keep IDs and control types
stable to retain focus and local state. Closing the preview stops polling.
