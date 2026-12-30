//! Window-independent grid model and view callbacks.
use canto_core::{Rect, virtual_list::VirtualList};
use std::collections::HashMap;
mod sheet;
pub trait GridView {
    fn grid_columns(
        &mut self,
        id: u64,
        area: Rect,
        headers: &[String],
        grid: &mut DataGrid,
        columns: (usize, usize, usize),
        cell: impl FnMut(usize, usize) -> String,
    );
    fn highlight(&mut self, rect: Rect);
    fn click(&self) -> Option<(u64, usize)>;
    fn pointer_x(&self) -> f32;
    fn extend_selection(&self) -> bool;
}
/// Sort order and a virtualized row viewport. The model owns the rows.
pub struct DataGrid {
    pub rows: VirtualList,
    pub sort: Option<(usize, bool)>,
    pub selected: Option<usize>,
}
impl DataGrid {
    pub fn new(count: usize, row_height: f32) -> Self {
        Self {
            rows: VirtualList::new(count, row_height),
            sort: None,
            selected: None,
        }
    }
    pub fn sort_by(&mut self, index: usize) {
        self.sort = Some((index, !matches!(self.sort,Some((n,true)) if n==index)));
        self.selected = None;
        self.rows.jump_to(0.);
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Cell {
    pub row: u64,
    pub column: usize,
}

enum Line {
    Group(String),
    Item(usize),
}

/// Rows have stable IDs and equally many text columns. The view index is
/// rebuilt on edits and query changes, never on ordinary scroll frames.
pub struct Table {
    rows: Vec<(u64, Vec<String>)>,
    index: HashMap<u64, usize>,
    headers: Vec<String>,
    lines: Vec<Line>,
    grid: DataGrid,
    filter: String,
    group: Option<usize>,
    selected: Option<Cell>,
    anchor: Option<Cell>,
    anchor_line: Option<usize>,
    columns: (usize, usize, usize),
}
impl Table {
    pub fn new(
        headers: &[&str],
        rows: Vec<(u64, Vec<String>)>,
        height: f32,
    ) -> Result<Self, String> {
        if !height.is_finite() || height <= 0. {
            return Err("invalid row height".into());
        }
        if headers.is_empty() || rows.iter().any(|(_, cells)| cells.len() != headers.len()) {
            return Err("expected one cell per column".into());
        }
        let index: HashMap<_, _> = rows
            .iter()
            .enumerate()
            .map(|(i, (id, _))| (*id, i))
            .collect();
        if index.len() != rows.len() {
            return Err("duplicate row ID".into());
        }
        let mut table = Self {
            grid: DataGrid::new(rows.len(), height),
            rows,
            index,
            headers: headers.iter().map(|s| s.to_string()).collect(),
            lines: vec![],
            filter: String::new(),
            group: None,
            selected: None,
            anchor: None,
            anchor_line: None,
            columns: (0, 0, headers.len()),
        };
        table.rebuild();
        Ok(table)
    }
    fn rebuild(&mut self) {
        let mut order: Vec<_> = self
            .rows
            .iter()
            .enumerate()
            .filter_map(|(i, (_, row))| {
                (self.filter.is_empty()
                    || row
                        .iter()
                        .any(|cell| cell.to_lowercase().contains(&self.filter)))
                .then_some(i)
            })
            .collect();
        let rows = &self.rows;
        if let Some((col, ascending)) = self.grid.sort {
            order.sort_by(|&a, &b| {
                let cmp = rows[a].1[col].cmp(&rows[b].1[col]);
                if ascending { cmp } else { cmp.reverse() }
            });
        }
        self.lines.clear();
        if let Some(col) = self.group {
            order.sort_by(|&a, &b| rows[a].1[col].cmp(&rows[b].1[col]));
            for group in order.chunk_by(|&a, &b| rows[a].1[col] == rows[b].1[col]) {
                self.lines.push(Line::Group(format!(
                    "{} ({})",
                    rows[group[0]].1[col],
                    group.len()
                )));
                self.lines.extend(group.iter().copied().map(Line::Item));
            }
        } else {
            self.lines.extend(order.into_iter().map(Line::Item));
        }
        self.grid.rows.resize(self.lines.len());
        self.anchor_line = self.anchor.and_then(|a| self.line_of(a));
        self.grid.selected = self.selected.and_then(|cell| {
            self.lines
                .iter()
                .position(|line| matches!(line,Line::Item(i) if rows[*i].0==cell.row))
        });
    }
    /// Filter all columns by case-insensitive substring. Group headings are
    /// ordered by key and each group uses the current stable text sort.
    pub fn query(
        &mut self,
        filter: &str,
        group: Option<usize>,
        sort: Option<(usize, bool)>,
    ) -> Result<(), String> {
        if group
            .into_iter()
            .chain(sort.map(|s| s.0))
            .any(|col| col >= self.headers.len())
        {
            return Err("unknown column".into());
        }
        self.filter = filter.to_lowercase();
        self.group = group;
        self.grid.sort = sort;
        self.grid.rows.jump_to(0.);
        self.rebuild();
        Ok(())
    }
    pub fn scroll(&mut self, pixels: f32) -> bool {
        self.grid.rows.scroll(pixels)
    }
    pub fn selected(&self) -> Option<Cell> {
        self.selected
    }
    pub fn get(&self, cell: Cell) -> Option<&str> {
        self.rows[*self.index.get(&cell.row)?]
            .1
            .get(cell.column)
            .map(String::as_str)
    }
    pub fn edit(&mut self, cell: Cell, value: &str) -> bool {
        let Some(&i) = self.index.get(&cell.row) else {
            return false;
        };
        let Some(text) = self.rows[i].1.get_mut(cell.column) else {
            return false;
        };
        if text == value {
            return false;
        }
        value.clone_into(text);
        if self.affects_order(cell.column) {
            self.rebuild();
        }
        true
    }
    /// Keep the first `pinned` columns visible and page the rest horizontally.
    /// The moving range uses original column numbers, as do sort and selection.
    pub fn set_columns(&mut self, pinned: usize, moving: std::ops::Range<usize>) -> bool {
        if pinned > moving.start
            || moving.start > moving.end
            || moving.end > self.headers.len()
            || (pinned == 0 && moving.is_empty())
        {
            return false;
        }
        self.columns = (pinned, moving.start, moving.end);
        true
    }
    /// Draw virtualized rows and return the activated cell, if any.
    pub fn render(&mut self, panel: &mut impl GridView, id: u64, area: Rect) -> Option<Cell> {
        if area.w <= 0. || area.h <= 38. {
            return None;
        }
        let headers = &self.headers;
        let old = self.grid.sort;
        let (pinned, first, end) = self.columns;
        let width = area.w / (pinned + end - first) as f32;
        let mut columns = (0..pinned).chain(first..end);
        panel.grid_columns(
            id,
            area,
            headers,
            &mut self.grid,
            self.columns,
            |line, col| match &self.lines[line] {
                Line::Group(label) if col == (if pinned == 0 { first } else { 0 }) => label.clone(),
                Line::Group(_) => String::new(),
                Line::Item(index) => self.rows[*index].1[col].clone(),
            },
        );
        if old != self.grid.sort {
            self.rebuild();
            return None;
        }
        if let (Some(focus), Some(row)) = (self.selected, self.grid.selected) {
            let anchor_row = self.anchor_line.unwrap_or(row);
            let col = self
                .anchor
                .filter(|_| self.anchor_line.is_some())
                .unwrap_or(focus)
                .column;
            let selected = col.min(focus.column)..=col.max(focus.column);
            let mut slots = columns
                .clone()
                .enumerate()
                .filter_map(|(n, c)| selected.contains(&c).then_some(n));
            if let Some(left) = slots.next() {
                let right = slots.last().unwrap_or(left);
                let rows = &self.grid.rows;
                for i in rows.visible(0) {
                    if (row.min(anchor_row)..=row.max(anchor_row)).contains(&i)
                        && matches!(self.lines[i], Line::Item(_))
                    {
                        let top = area.y + 38. + rows.position(i).max(0.);
                        let bottom = (area.y + 38. + rows.position(i + 1)).min(area.y + area.h);
                        panel.highlight(Rect::new(
                            area.x + left as f32 * width,
                            top,
                            (1 + right - left) as f32 * width,
                            bottom - top,
                        ));
                    }
                }
            }
        }
        let (key, part) = panel.click()?;
        if key != id || part <= headers.len() {
            return None;
        }
        let line = part - headers.len() - 1;
        let Some(Line::Item(index)) = self.lines.get(line) else {
            self.grid.selected = None;
            self.selected = None;
            self.anchor = None;
            self.anchor_line = None;
            return None;
        };
        let slot = ((panel.pointer_x() - area.x) / width) as usize;
        let column = columns.nth(slot)?;
        let cell = Cell {
            row: self.rows[*index].0,
            column,
        };
        self.select(cell, panel.extend_selection());
        Some(cell)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn grouped_edits_follow_ids_across_filter_and_sort() {
        let mut table = Table::new(
            &["Name", "Team"],
            vec![
                (55, vec!["Zoe".into(), "Red".into()]),
                (22, vec!["Ada".into(), "Red".into()]),
                (99, vec!["Ben".into(), "Blue".into()]),
            ],
            32.,
        )
        .unwrap();
        let cell = Cell { row: 55, column: 0 };
        table.selected = Some(cell);
        table.query("RED", Some(1), Some((0, true))).unwrap();
        assert!(matches!(&table.lines[0], Line::Group(title) if title == "Red (2)"));
        assert_eq!(table.grid.selected, Some(2));
        assert!(table.edit(cell, "Abe"));
        assert_eq!(table.grid.selected, Some(1));
        assert_eq!(table.get(cell).unwrap(), "Abe");
        table.query("Blue", None, None).unwrap();
        assert_eq!(table.grid.selected, None);
        assert_eq!(table.selected(), Some(cell));
        table.query("", None, Some((0, false))).unwrap();
        assert_eq!(table.grid.selected, Some(2));
        assert!(table.query("", Some(4), None).is_err());
        assert!(
            Table::new(
                &["x"],
                vec![(1, vec!["a".into()]), (1, vec!["b".into()])],
                20.
            )
            .is_err()
        );
    }
}

impl Table {
    /// Validate stable IDs and column bounds before changing any cells.
    /// Duplicate destinations are rejected. Rebuild the sorted view at most once.
    pub fn edit_batch(&mut self, edits: &[(Cell, &str)]) -> Result<usize, String> {
        let mut targets = std::collections::HashSet::with_capacity(edits.len());
        for &(cell, _) in edits {
            if self.get(cell).is_none() || !targets.insert((cell.row, cell.column)) {
                return Err("unknown or duplicate cell".into());
            }
        }
        let mut count = 0;
        let mut reindex = false;
        for &(cell, value) in edits {
            let dst = &mut self.rows[self.index[&cell.row]].1[cell.column];
            if dst != value {
                value.clone_into(dst);
                count += 1;
                reindex |= self.affects_order(cell.column);
            }
        }
        if reindex {
            self.rebuild();
        }
        Ok(count)
    }
}
#[test]
fn invalid_batch_leaves_original_cells() {
    let mut t = Table::new(&["Title"], vec![(1, vec!["a".into()])], 24.).unwrap();
    let a = Cell { row: 1, column: 0 };
    assert!(t.edit_batch(&[(a, "b"), (a, "c")]).is_err());
    assert_eq!(t.get(a), Some("a"));
}
