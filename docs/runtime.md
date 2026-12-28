# Retained runtime

## Input

Keep one `ui::events::Events` per `Ui`. Register listeners by id with `on`. The empty id observes the root. A named root also receives its own listeners. Capture goes from root through target, bubble goes back through the root. Anonymous nodes participate through their ancestors. Listeners may edit text and control values. Replace whole trees between dispatches with a fresh dispatcher.

```rust
use canto_canvas::ui::events::{EventKind, EventPhase, Events};

let mut events = Events::default();
events.on("save", EventPhase::Bubble, |e, ui| {
    if e.kind == EventKind::Click {
        ui.set_text("status", "Saved");
    }
});
```

Call `pointer` with logical coordinates, `wheel` with logical deltas and `key` with the winit logical key, modifiers and press state. A primary press captures its target through release or `cancel`. Drag reports per-move deltas. Call `cancel` on focus loss or touch cancellation. A button still requires release inside its bounds. Use `emit` for named application events with a string payload.

For a parent with at least 64 leaf children, the first hit test can build a
bounds index in paint order. Subsequent queries skip ranges outside the
pointer. Clipping, disabled controls, passthrough and exact transforms still
use the ordinary hit checks. Scrolling uses the current transform. Layout and
style resolution discard old indexes, and direct mutable element access
invalidates the parent index. Overlapping or moving content may need a full
scan. See [cold and repeated pointer timings](../comparisons/render/README.md#pointer-hit-testing).


`stop_propagation` finishes listeners at the current node. `prevent_default` vetoes raw input before control behavior. Click, slide, focus and blur are notifications. The returned `Action` also supports the typed compiler adapter, so avoid processing it twice.

Tab and Shift+Tab cycle through enabled, visible buttons and sliders. Positive tabindex values come first in ascending order. Ties, zero and omitted values follow document order. Negative values allow explicit focus but skip sequential navigation. Space and Enter activate buttons. Arrows change sliders by 0.05, Home and End select endpoints. To open a modal, save `ui.focused_id()` as an owned string and call `events.trap_focus(&mut ui, Some("dialog"))`. Release with `None` and restore focus with `events.focus`. A subtree without enabled controls cannot become a trap.

## Components

`Component::mount(ui, events)` sends Mount to the root. Attach tracked reads with `bind` or `bind_text`. Signal writes during a listener queue the latest value, so the listener can hold a mutable view safely. Call `sync()` before layout. It flushes pending values in binding order and emits one Update if anything was applied. `pending()` signals another frame when an update listener changes a binding. Drop sends Unmount after cancelling a pending drag and releases the component's effects and cleanup callbacks. The component's `context` also holds typed services.

```rust
use canto_canvas::prelude::*;

let count = signal(0);
let mut events = Events::default();
let writer = count.clone();
events.on("add", EventPhase::Bubble, move |e, _| {
    if e.kind == EventKind::Click { writer.update(|n| *n += 1); }
});
let ui = Ui::parse("<Window><Text id='total'/><Button id='add'>Add</Button></Window>", "")?;
let mut component = Component::mount(ui, events);
component.bind_text("total", move || count.get())?;
component.sync();
```

`KeyedList<K,T>` stores row state in display order. Pass stable keys to `reconcile` and create the state for each new key in its mount closure. Use the supplied scope to own row effects and cleanup callbacks. Reordering preserves state and removing a key drops its scope. A duplicate returns the conflicting key before any changes. Use `get_mut` for row updates and `iter` to supply the ordered data to your renderer. Mounted [keyed XML rows](components.md#reactive-conditions-and-keyed-lists) use this same scope lifetime. Call `component.node_scope(&id)` to attach effects and cleanup to a named control. Removing the control or changing its tag releases that scope. A later insertion with the same ID gets a fresh scope.

For generated views, `Component::reactive(read, view::reconcile, events)` and `App::reactive(read, view::reconcile)` track reads and batch tree replacement until `try_sync()`. A failed render returns an error and keeps the previous tree mounted. The next valid props change can recover. The native runner calls `sync()` and logs errors. A named child receives local Mount and Unmount notifications. Surviving controls keep their scopes and active pointer capture across moves. The root receives one Update per successful flush. Independent bindings are reapplied after replacement, so keep their read closures free of side effects.

## Desktop accessibility

With the `desktop` feature, the App scene supplies an AccessKit tree and routes assistive requests through `Events::accessibility_action`. An embedded scene can use the same two Scene methods. Focus, click and slider notifications reach the same listeners as keyboard and pointer interactions. The dispatcher rejects requests outside an active focus trap. Hidden or disabled ancestors block actions.

```xml
<Window>
    <Button id="alerts" role="switch" aria-label="Alerts"
            aria-description="Notify me about new messages"/>
    <Text id="status" role="status"/>
    <Image id="logo" alt="Canto"/>
</Window>
```

On runtime XML, set `aria-label`, `aria-description`, image `alt`, `aria-hidden="true"` and `aria-live` (polite, assertive or off). Status and alert roles default to polite and assertive announcements. Use `ui.set_checked` for checkbox, switch, radio and tab buttons to expose current state. Click handlers own state changes. Other supported roles include link buttons, group, list, listitem, dialog, heading, navigation, tablist and tabpanel. Avoid placing focusable controls under `aria-hidden`. Use CSS `display:none` to remove content from both navigation and the accessibility tree. Compiled views and Program snapshots retain role, alt, tabindex, aria-*, draggable and dropzone metadata by expanded element index. Use aria-labelledby and aria-describedby with whitespace-separated final IDs. Hidden or missing references are ignored. aria-expanded accepts true or false.

## Single-window app

Save this as `main.ui` in the working directory.

```xml
<Window>
    <Button id="save">Save</Button>
    <Text id="status" role="status">Ready</Text>
</Window>
```

In `main.css`, set the layout and visible focus colors.

```css
Window { padding: 24px; gap: 16px; background: #18253a; color: white; }
Button { width: 140px; height: 48px; background: #2555a6; }
Button:focus-visible { background: #8b4513; }
```

Use this entry point in a Cargo project with a `canto-canvas` dependency.

```rust
use canto_canvas::prelude::*;

fn main() -> Result<(), String> {
    App::new().title("Tasks").size(1200, 800)
        .view("main.ui").style("main.css")
        .on_click("save", |ui| { ui.set_text("status", "Saved"); })
        .run()
}
```

Use `build()` in place of `run()` to load, mount and lay out the component without a window or GPU. The runtime loader expands nested includes, slots and scoped styles. Typed props, XML event bindings, conditionals and loops use the [build-time compiler](components.md). For reactive data, attach a binding in `.setup(move |c| c.bind_text("status", move || message.get()))`. The native runner dispatches primary mouse and single-touch input, wheel events and logical keys. A second touch cancels the active press. Use a custom Scene for multiple windows, mobile lifecycle hooks or custom Canvas painting.

## Embedded sources and drawing

Use `App::from_ui(Ui::parse(include_str!("main.ui"), include_str!("main.css"))?)` for packaged strings or pass an already compiled Ui. Choose either a prepared view or file paths. `App::run_with_canvas` accepts an initialization callback returning `Result<(), String>` and a custom drawing callback for Canvas elements. The latter receives the canvas and current element. See the [drawing and asset guide](rendering.md).

Primary pointer transitions emit PointerEnter and PointerLeave on the hit element. Consecutive clicks on the same button within four logical pixels and 400 ms emit DoubleClick after the second Click. Secondary presses send ContextMenu. The app emits Resize on first render and logical size changes. After a frame the app sends queued [animation events](text-motion.md) to listeners. Custom hosts may drain them directly or call `events.animations(&mut ui)` and request a follow-up frame when it returns true.

## Drop routing

Mark a named pointer target with `draggable="true"`. Once movement reaches four logical pixels, DragStart can veto the drag with prevent_default. Releasing an active drag skips normal button activation and dispatches Drop with the source ID and logical coordinates to the nearest enabled `dropzone="true"` ancestor of the hit. Cancellation discards the pending drop. FileDrop carries a native path, which the application decides how to handle. No automatic file reads occur. Embedded hosts call Events::drop_file with the last client pointer coordinates. Active modal scope applies to both routes.
