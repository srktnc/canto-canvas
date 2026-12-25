# Controls, editing and virtual lists

These examples use a retained Canto view and draw interactive controls in Canvas slots. The application owns the values. The panel stores pointer capture, keyboard focus and popup state between frames.

## Widget Gallery

![A form controlling a live orbital drawing](gallery.png)

```sh
cargo run --release --example gallery
cargo run --release --example gallery -- target/editor.png editor
cargo run --release --example gallery -- target/workspace.png files
```

The [gallery host](../examples/gallery/main.rs) demonstrates three workspaces.

- **Controls** adjusts the geometry, palette and movement of a live line drawing. Expand the bottom row for the HSL and date pickers. The HSL channels replace the selected palette while this section is expanded.
- **Editor** supports typing, drag selection, native IME events, clipboard shortcuts, undo and redo. The 100k lines and Sample buttons each replace the in-memory document. Neither writes to disk.
- **Workspace** lists entries under the project directory used at compile time. Drag the divider, switch dock sides, click a heading to sort or select a folder and press Enter folder. The example only lists directories and metadata. It requires the source directory to remain available.
- Press **/** outside a text field for the command palette. Type to filter and press Enter on a matching command. Right-click for the context menu. Escape closes overlays. Tab and Shift+Tab cycle buttons and controls in a panel. Arrow keys adjust focused values.

### Embed a control

Keep one `Widgets` instance for the lifetime of each panel. Call `widgets.event(window, &event)` in your scene's event handler, then draw the panel from a Canvas callback. IDs must be unique within the panel and stable between frames.

```rust
use canto_canvas::{paint::{Canvas, Rect}, widgets::Widgets};

fn controls(widgets: &mut Widgets, canvas: &mut Canvas, area: Rect, enabled: &mut bool) {
    widgets.draw(canvas, area, |p| {
        p.checkbox(1, Rect::new(area.x, area.y, 180., 36.), "Auto preview", enabled);
    });
}
```

Use `Widgets::has_pending_input()` before drawing if an interaction updates content drawn earlier in the frame. A following redraw lets that content see the new state. `Panel::modal` makes preceding controls inert. For text input, forward events to the active editor first. The gallery shows how to route focus and IME while overlays are open.

| API | Controls |
| --- | --- |
| [Panel](../src/widgets.rs) | Buttons, icon buttons, badges, labels, cards, dividers, tooltips, spinner, progress, checkboxes, radio groups, switches, sliders, number steppers, dropdowns, tabs, accordions, modal surfaces and toasts |
| [Composite controls](../src/widgets/composite.rs) | HSL picker, swatches, year/month/day steppers, dock split, tree rows, data grid, file explorer, editor fields, command palette and context menu |
| [Editor](../src/editor/view.rs) | Single-line or multiline editing, styling callbacks, IME, selection and scroll |
| [VirtualList](../src/virtual_list.rs) | Fixed and variable extents, viewport ranges, offset lookup, anchoring, thumb dragging, smooth scrolling and inertial motion |

The controls are composable drawing and input functions. The host decides which model to bind, when to dismiss a modal, how to sort a grid and when to advance animations. Icons use supplied glyphs. Fonts and images can also be drawn through the canvas. Composite widgets do not automatically generate platform accessibility nodes.

## Text and input

The [document model](../src/editor.rs) stores text as UTF-8. Selection and highlighting offsets are bytes. Caret movement and deletion use grapheme boundaries. The model indexes hard line breaks and records up to 256 edit deltas for undo. `Editor::new(text, false)` normalizes pasted line breaks to spaces. Multiline editing paints visible hard lines with horizontal scrolling to keep the caret visible. Changes near the beginning of a large document still move the following bytes and line offsets.

The editor consumes `WindowEvent::Ime` preedit and commit events. Call `Editor::synchronize_ime` with the current window after drawing to update candidate placement. The command modifier is Command on macOS and Control elsewhere. Clipboard failures surface in `Editor::clipboard_error`. Cutting only deletes after the clipboard accepts the text.

`Editor::highlight` takes a function that maps a row and its text to colored or underlined ranges. The bundled Rust highlighter is a line-local demonstration. It has no cross-line parser state. Use an application highlighter for semantic styling.

Retained labels cache their most recent wrap for text up to 8,192 bytes and 128 lines. FemtoVG handles bidi shaping and glyph atlases. Selection follows visual glyph clusters, with evenly divided advances inside multi-grapheme ligatures. Keyboard movement is logical. Font coverage determines script and emoji availability. The editor accepts a registered FemtoVG font ID in `Editor::font`. Color emoji and complete platform-specific IME behavior have not been verified.

## Color Atlas

![A custom scrollbar and one expanded color among 100,000 generated rows](atlas.png)

```sh
cargo run --release --example list
cargo run --release --example list -- target/atlas.png
cargo run --release --example list -- --bench
```

The [atlas](../examples/list/main.rs) computes labels, RGB values and miniature swatches for the visible rows. Click a row to expand its tonal ramp. Use the wheel, drag the thumb or press Home, End, Page Up or Page Down. The benchmark jumps across 100,000 entries in a 1280 × 800 offscreen texture. It warms up 20 frames, records 120 frames, checks the visible row count and waits for GPU completion. It excludes readback and presentation.

`VirtualList` describes one axis in logical pixels. Fixed-size data uses constant memory. Measuring individual items allocates a Fenwick tree of size deltas for logarithmic prefix and position queries. Call `resize` as data arrives and `measure` after a row changes size. Use one axis per direction to virtualize a two-dimensional viewport.

```rust
use canto_canvas::virtual_list::VirtualList;

let mut rows = VirtualList::new(100_000, 40.);
let mut columns = VirtualList::new(1_000, 120.);
rows.set_viewport(600.);
columns.set_viewport(800.);
rows.jump_to(500_000.);
for row in rows.visible(1) {
    for column in columns.visible(1) {
        let position = (columns.position(column), rows.position(row));
        // Draw the model cell at this viewport-relative position.
    }
}
```

During smooth or inertial scrolling pass elapsed wall time to `advance` and request frames while `is_moving()` is true. A false return from `scroll` means the host can offer that delta to an ancestor. Scrollbars, overscan, fetching the next page and nested event routing are controlled by the host.
