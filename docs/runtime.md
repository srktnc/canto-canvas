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

`stop_propagation` finishes listeners at the current node. `prevent_default` vetoes raw input before control behavior. Click, slide, focus and blur are notifications. The returned `Action` also supports the typed compiler adapter, so avoid processing it twice.

Tab and Shift+Tab cycle through enabled, visible buttons and sliders in document order. Space and Enter activate buttons. Arrows change sliders by 0.05, Home and End select endpoints. To open a modal, save `ui.focused_id()` as an owned string and call `events.trap_focus(&mut ui, Some("dialog"))`. Release with `None` and restore focus with `events.focus`. A subtree without enabled controls cannot become a trap.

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

`KeyedList<K,T>` stores row state in display order. Pass stable keys to `reconcile` and create the state for each new key in its mount closure. Use the supplied scope to own row effects and cleanup callbacks. Reordering preserves state and removing a key drops its scope. A duplicate returns the conflicting key before any changes. Use `get_mut` for row updates and `iter` to supply the ordered data to your renderer. This manages state independently of the compiler's positional XML `each` expansion.
