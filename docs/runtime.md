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
