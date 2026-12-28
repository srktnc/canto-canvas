# Editable grids and lazy trees

Use the [data models](../src/widgets/data.rs) inside [Widgets::draw](widgets.md). Both controls draw visible rows through the existing panel controls. Pass wheel deltas to `scroll` when the pointer is over the corresponding panel. Reserve distinct widget IDs for every tree item and table.

## Table

```rust
use canto_canvas::widgets::data::Table;

let mut table = Table::new(
    &["Name", "Team"],
    vec![(40, vec!["Ada".into(), "Red".into()]),
         (12, vec!["Zoe".into(), "Red".into()])],
    32.,
)?;
table.query("red", Some(1), Some((0, true)))?;
```

This query filters across all text columns, groups by team and orders names ascending within each group. Text sorting is lexicographic. Clicking a heading changes the sort. Reapply the query when search text or grouping changes.

`table.draw(panel, 50, area)` returns a `Cell` on activation. Keep that cell with `table.editor(cell)`, a single-line editor initialized from the value. Draw the editor with `panel.text_input` and forward window events to it as in the gallery. Commit with `table.edit(cell, editor.document.text())` or discard the editor on Escape. The row ID stays valid when the cell moves after sorting or disappears from the filter. Group headings have no editable cells.

## Tree

```rust
use canto_canvas::widgets::data::{Item, Tree};

let mut tree = Tree::new(vec![
    Item { id: 100, label: "Inbox".into(), branch: true },
], 28.)?;
```

When `tree.draw(panel, area)` returns a branch ID, fetch its children once. Pass them to `tree.resolve(id, Some(children))`. An empty list makes the branch a leaf. A failed load can use `tree.resolve(id, None)` to enable a retry. A branch can close while the request runs and reopen later with the cached children. Duplicate IDs are rejected before modifying the tree.

Drag a row onto another row to insert the dragged subtree before the target, including across parents. The same operation is available as `tree.move_before(source, target)`. Cycles are rejected. `tree.visible()` exposes the expanded order as ID and depth pairs. The host owns persistence, keyboard shortcuts and accessibility integration.

## Graphs and charts

Insert stable IDs and `Node { title, at }` values into [Graph](../src/widgets/graph.rs). Pass pointer positions relative to the drawing rectangle to `pointer` and `zoom_at`. Drag a node to move it or drag empty space to pan. Drag from a right port to a left port to connect nodes. Clicking a left port disconnects it. Each input accepts one source. The graph rejects cycles.

`Plot::Line`, `Bars`, `Pie` and `Radar` take slices of numbers. `Candles` takes a slice of four-value arrays in open, high, low, close order. Supply the drawing rectangle and color to `draw`.

## Terminal sessions

The desktop `terminal` feature provides [Terminal](../src/terminal.rs). Start a trusted local program explicitly, forward input with `write`, call `poll` to process output and draw the cells from `screen`. The host owns input bindings and painting. Running a terminal gives its child process the permissions of the host application.

## Navigating and exchanging cells

Route focused key presses to `tree.navigate(key)` or `table.navigate(key, shift)`. Trees use arrows to step, expand, enter children and return to a parent. Handle an ID returned by navigate exactly like the pending load from draw. Home, End and page keys reveal rows. Tables extend selections with Shift and highlight only visible cells. Home and End reach the first and last column.

`table.select(cell, false)` starts a rectangle. Extend it with `table.select(other, true)`. Copy with `table.copy_tsv()` and paste using `table.paste_tsv(cell, &text)?`. The latter returns the number of changed cells. Group headers are skipped. Quoted tabs, doubled quotes and multiline cells round-trip. Pasting validates every row and column before changing data. Indices are fixed before writes so a change to the sort key cannot redirect the next row. The host owns clipboard access.

## Large menus

`Panel::dropdown` limits its popup to ten rows or the space above or below the control. Arrow and page keys, Home, End and the wheel move the highlight. Enter or Space commits. Escape cancels, and Tab proceeds to the next control. For embedding, `Widgets::key` accepts logical named keys without a window.

Use `graph.select_rect(rect, extend)` for a marquee relative to the graph viewport. Negative widths or heights work for reverse drags. Drag a selected node to move the group or click an unselected node to replace it. `graph.selected()` yields stable IDs. Titles are clipped inside node bodies. Link culling considers both Bézier control points so a cable crossing the viewport is retained even when neither endpoint is visible.

For dense Plot::Line data, the renderer groups samples by approximate output columns and emits up to four points per bucket in time order. Use line_at with the plot rectangle and pointer x to retrieve a raw sample. This assumes evenly spaced samples. The tradeoffs and timing are in [controls measurements](../comparisons/controls/README.md).
