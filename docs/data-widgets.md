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
