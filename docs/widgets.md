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
| [Panel](../crates/components/canto-controls/src/lib.rs) | Buttons, icon buttons, badges, labels, cards, dividers, tooltips, spinner, progress, checkboxes, radio groups, switches, sliders, number steppers, dropdowns, tabs, accordions, modal surfaces and toasts |
| [Composite controls](../crates/components/canto-controls/src/composite.rs) | HSL picker, swatches, year/month/day steppers, dock split, tree rows, data grid, file explorer, editor fields, command palette and context menu |
| [Editor](../crates/extensions/canto-editor-view/src/lib.rs) | Single-line or multiline editing, styling callbacks, IME, selection and scroll |
| [VirtualList](../crates/foundation/canto-virtual-list/src/lib.rs) | Fixed and variable extents, viewport ranges, offset lookup, anchoring, thumb dragging, smooth scrolling and inertial motion |

The controls are composable drawing and input functions. The host decides which model to bind, when to dismiss a modal, how to sort a grid and when to advance animations. Icons use supplied glyphs. Fonts and images can also be drawn through the canvas. Composite widgets do not automatically generate platform accessibility nodes.

## Text and input

The [document model](../crates/extensions/canto-editor/src/lib.rs) stores text as UTF-8. Selection and highlighting offsets are bytes. Caret movement and deletion use grapheme boundaries. The model indexes hard line breaks and retains up to 256 edit deltas for undo. Older edits are pruned against a 16 MiB history budget, with the latest change retained. `Editor::new(text, false)` normalizes pasted line breaks to spaces. Multiline editing paints visible hard lines with horizontal scrolling to keep the caret visible. Multiline documents with a line break switch to a [block-indexed piece table](../crates/extensions/canto-editor/src/pieces.rs) at 128 KiB. For viewport code use `line()`, `line_range()` and `len_bytes()`. The first `text()` call after a change may assemble a contiguous copy of the entire document.

With built-in fonts and pixel-aligned viewports, editors with at least four visible rows reuse a GPU surface. The style callback still runs to detect changes. `Editor::painted_rows()` counts rows rasterized during the last draw. When the viewport and scroll position align to whole rows, scrolling reuses the existing rows and wraps the surface at presentation. A partial row or resize can invalidate the whole viewport. See the [paired scroll measurements](../comparisons/qualification/README.md). See the [storage and rendering measurements](../comparisons/dynamic/retained.md).

The editor consumes `WindowEvent::Ime` preedit and commit events. Call `Editor::synchronize_ime` with the current window after drawing to update candidate placement. The command modifier is Command on macOS and Control elsewhere. Clipboard failures surface in `Editor::clipboard_error`. Cutting only deletes after the clipboard accepts the text.

`Editor::highlight` takes a function that maps a row and its text to colored or underlined ranges. The bundled Rust highlighter is a line-local demonstration. It has no cross-line parser state. See Canto Code below for a tree-sitter-backed example.

Retained labels cache their most recent wrap for text up to 8,192 bytes and 128 lines. FemtoVG handles bidi shaping and glyph atlases. Selection follows visual glyph clusters, with evenly divided advances inside multi-grapheme ligatures. Keyboard movement is logical. Font coverage determines script and emoji availability. The editor accepts a registered FemtoVG font ID in `Editor::font`. GPU labels and the editor use [system color emoji](text-motion.md#system-color-emoji) where available. Complete platform-specific IME behavior remains unverified.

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

## Canto Code

![Canto Code showing the built-in spectrum sample with syntax, outline, literal find and replace](code.png)

```sh
cargo run --release --features code --example code
cargo run --release --features code --example code -- target/code.png
cargo run --release --features code --example code -- --workspace ./examples
cargo run --release --features code --example code -- --bench
```

The [native editor](../examples/code/main.rs) opens three in-memory examples by default. The path form renders a PNG using only the built-in Rust sample. Local files are available exclusively with the explicit `--workspace` option. Use a trusted directory. The example is a text editor, not an execution environment. It does not run loaded code or fetch Markdown assets.

- Click a file to open it. Open documents retain edits when switching files. Use **Up** to return to the containing directory. A dot indicates edits. There is no autosave or close confirmation, so save work before closing the window.
- Use **Command+F** on macOS or **Ctrl+F** elsewhere to focus the search field. **F3** finds the next literal match. **Shift+F3** goes backward. Search is case-sensitive, wraps once and respects grapheme boundaries. **All** replaces every non-overlapping match as one undo step.
- Hold **Alt** and click to place another caret. **Command+D** or **Ctrl+D** adds the next occurrence of selected text. Type, paste or delete at all carets. Copy joins selected fragments in document order with newlines. Ordinary movement or Escape clears secondary carets.
- **Complete** and **Ctrl+Space** offer words from the document and Rust keywords. Click a suggestion to insert the suffix. This is lexical completion, without type checking or a language server.
- Click an outline entry to jump to its source. The adjacent minus or plus collapses or restores the section. Editing reopens folded ranges. Edits operate on the underlying text, including hidden rows within a selection.
- **Save** or **Command/Ctrl+S** writes an open workspace document. [Workspace](../crates/ui/canto-ui/src/editor/workspace.rs) skips hidden entries and symlinks, restricts paths to relative components, reads ordinary UTF-8 files up to 8 MiB and preserves uniform LF or CRLF endings. It checks for external content changes and read-only permissions before replacing a file with a temporary sibling. This is for a trusted local folder without hostile concurrent changes. File replacement may affect filesystem-specific metadata and hard links. The in-memory sample instead offers **Copy**.

The optional [analysis module](../crates/extensions/canto-syntax/src/analysis.rs) uses the Rust grammar's tree-sitter highlighting query and a symbol query. A changed byte window updates the syntax tree before captures are refreshed. Markdown headings, emphasis, inline and fenced code, and links use pulldown-cmark source offsets. Large inputs over 1 MiB or 20,000 lines skip full-file indexing and completion. Rust falls back to visible-line colors. The benchmark runs 20 warmups and 120 UTF-8 insertion/undo pairs on varying rows of the 100,000-line sample. Results measure document operations in microseconds and exclude rendering, parsing, file I/O and IME.

## Canto Forge

![Editable isometric island with hierarchy dock, asset shelf, live viewport and transform inspector](workbench.png)

```sh
cargo run --release --example workbench
cargo run --release --example workbench -- target/workbench.png
cargo run --release --example workbench -- --bench
```

The [workbench](../examples/workbench/main.rs) draws [procedural world geometry](../examples/workbench/world.rs) using a fixed-angle isometric projection. The scene and edit history live in memory.

| Interaction | Behavior |
| --- | --- |
| Click in the hierarchy or click a prop | Select the entity. Hidden props remain selectable in the hierarchy. |
| Drag a prop or use WASD | Move on the island's integer grid. One drag is one undo operation. |
| Drag empty space or middle-drag | Pan the camera. Zoom with the wheel around the cursor. **F** or **Frame** restores the view. |
| Drag a tab | Drop beside another tab to reorder, in the middle of a pane to stack, or near a pane edge to split. Drag dividers to resize. |
| Shift-drag a tab | Float it inside the window. Drag its title to move, the corner to resize, or drop its title on a docked tab to reattach. One tab always stays docked. |
| Save UI, Load UI, Reset UI | Save or restore `forge-layout.json` in the working directory, or reset the current layout. Save overwrites this file. The scene is separate. |
| Inspector | Toggle visibility and edit X, Y, elevation, scale or tint. Duplicate and Delete operate on the selected item. At least one entity remains. |
| Asset shelf | Add a tower, tree, crystal or cargo crate on an unused tile when available. |
| Play and Pause | Animate the radio signal, orbit, floating crystals and water. This is a visual preview, without physics or script simulation. |

Use [DockLayout](../crates/components/canto-controls/src/docking.rs) with `Panel::dock_area` and a fixed list of titles. Keep the title order stable across sessions. The callback receives each visible tab index and its content rectangle. Use `Widgets::over_dock` for custom pointer routing when windows overlap. Restore with `DockLayout::from_json` to check the tab inventory, active selections, ratios and floating bounds before replacing the live workspace.

The benchmark forces 120 rendered frames after 20 warmups, with a deterministic time parameter and explicit GPU completion waits on an offscreen RGBA8 1280 × 800 target. Window presentation and readback are excluded.

### Retained text styling

Styles on retained text elements apply to measurement, paint and selection. The source string remains intact. The [public text checks](../tests/text_styles.rs) cover constrained widths with automatic height, transformed selection, right-to-left hit testing, invalid values and a GPU underline test.

| Properties | Implemented behavior |
| --- | --- |
| `word-break`, `text-indent`, `text-align-last` | Normal or grapheme-safe break-all. The first displayed line accepts a pixel indent. The final displayed line uses auto, left, center or right alignment. |
| `line-clamp`, `max-lines` | Positive line counts or none. Clamp adds an ellipsis on overflow. Max-lines cuts off extra rows. The last of these declarations wins. |
| `text-transform`, `tab-size` | Uppercase, lowercase, capitalize or none. Casing is locale-independent and capitalization follows whitespace. Each tab expands to a fixed count of 1–64 spaces. Case expansions and tabs map back to source graphemes during selection. |
| `font-width`, `font-stretch`, `font-optical-sizing` | Width percentages and named widths request the wdth font axis. Optical sizing auto requests opsz in points, and none leaves the font's default. Explicit variation settings take precedence. A visible change requires a font with that axis. |
| `text-decoration-color`, `text-decoration-style`, `text-decoration-thickness`, `text-underline-offset`, `text-underline-position` | Combine with a decoration line. Choose solid, double, dotted, dashed or wavy. Thickness and offset accept pixels. Underline position supports auto and under. Customized decorations use font-size-relative placement and have no skip-ink pass. |

## Moving tabs across native windows

Run `cargo run --example dock_windows`. Move the Output tab between Studio and Monitor using its button. Each host creates a separate canvas and GPU resources. Both share one DockWindows model and gain value. Closing a host merges its dock tree into the survivor.

Use global labels in every `Panel::dock_window` call. Use `transfer(source, destination, tab, None)` to split a tab out to a new slot and pass `Some((target, Placement::After))` for an occupied slot. The final tab removes its source slot. A slot must keep a docked anchor while it still has floating panels. The host creates and closes native windows. Drag previews remain local to each window. Save the full model with to_json and restore with from_json, passing the same total tab count.

## Property inspector

`Panel::inspector(area, scroll, fields, changed)` draws 36-pixel rows from borrowed application values. Pass distinct IDs and a callback to track changed fields. A Section opens or closes the rows up to the next section. Supported controls are Toggle, Integer, Scalar, Choice and ReadOnly. Use finite nonempty numeric ranges and a panel at least 120 logical pixels wide. Only fully visible controls accept input. Clamp scrolling to the returned height minus the viewport. See the Output panel in [dock_windows](../examples/dock_windows.rs).

## Curve and gradient studio

![Paired curve and color stop controls](curve-studio.png)

Run `cargo run --example curve_studio` or supply a PNG path for a deterministic still. The preview uses the actual Timeline and GradientEditor values from the lower panel.

- `CurveEditor::new(track, view)` takes a rectangle in seconds and scalar units. Set snap to a positive number of seconds for quantized editing. Drag a handle to change both coordinates. Click the background to seek. Insert at the playhead or remove the selected key. Timeline::set_easing changes the outgoing segment. Keys cannot cross or occupy the same time.
- `GradientEditor::new(stops)` takes at least two strictly increasing normalized positions and straight RGBA colors. Click the ramp to insert an interpolated stop. Drag the handles to move them. Supply five stable IDs for the handles and the four RGBA sliders. Sample returns a straight-channel interpolation. At least two stops remain.
- Keep both models between frames. When draw returns true, request a redraw for content drawn before the controls. Use a dedicated widget group with stable IDs. The examples use host-owned state, without file persistence.

## Editor and command shortcuts

In multiline Editor controls, select lines and press Tab or Shift+Tab to indent or outdent as a single undoable transaction. Command on macOS or Control elsewhere with B or I toggles Markdown delimiters. Document::toggle_markup also supports strikethrough and backticks. This is source editing, without a WYSIWYG preview. Document::paste distributes lines across selections in document order when the counts match. Otherwise every caret receives the full payload.

The [gallery](../examples/gallery/main.rs) accepts Command+K on macOS or Control+K elsewhere. The Commands model ranks exact matches, prefixes, substrings and unordered word matches. Up and Down wrap. Page keys, Home and End move within the filtered results. Enter chooses the current command by its original index. Escape closes the overlay. Route editor text separately from navigation.

## Professional application models

- `DockLayout::constrain_float` clamps a floating rectangle to the live workspace after resizing. `DockWindows::transfer_group` moves several tabs together. The host manages window creation and native drag events. Save with `save_named` and pass the same set of unique panel keys in current order to `load_named`. Missing or duplicated keys reject the restore.
- `widgets::Shortcuts` associates command IDs with modifier chords. Resolve against the active scopes in priority order. The empty scope applies throughout the application. Window events and operating-system shortcut registration stay with the host.
- `History::transaction` applies a fallible edit to a temporary clone. A rejected edit preserves undo and redo. Use `Property::set_value` to validate preset values and `Property::apply_to` to update selected records.
- `GraphIndex::node_at` picks the topmost node body without a linear scan. Use viewport-relative coordinates and the same pan offset used to draw the graph. Rebuild the borrowed index after geometry changes.
- `TrackEditor::duplicate_at_playhead` duplicates selected values using the supplied interpolation. If any channel rejects the insertion, all channels stay unchanged.
- Pass statically linked `runtime::Plugin` descriptors to `Context::install_plugins`. Validation rejects duplicate IDs, cycles and missing dependencies before installing services. Parent plugins are visible in child contexts. Callbacks are trusted host functions. This API does not isolate callback side effects or load arbitrary native extensions.

See the [combined example](../examples/control_tasks.rs) and [CPU measurements](../comparisons/pro3/README.md).
