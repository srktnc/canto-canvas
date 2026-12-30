//! Rectangular selections use stable row IDs, ordered by the current view.
use super::{Cell, Line, Table};
use winit::keyboard::NamedKey;
impl Table {
    pub(super) fn line_of(&self, cell: Cell) -> Option<usize> {
        self.get(cell)?;
        if self.group.is_none() && self.filter.is_empty() && self.grid.sort.is_none() {
            return self.index.get(&cell.row).copied();
        }
        let index = self.index[&cell.row];
        self.lines
            .iter()
            .position(|l| matches!(l,Line::Item(i) if *i==index))
    }
    fn row_at(&self, line: usize) -> Option<u64> {
        match self.lines.get(line)? {
            Line::Item(i) => Some(self.rows[*i].0),
            Line::Group(_) => None,
        }
    }
    /// Select a visible cell, optionally extending the previous anchor.
    pub fn select(&mut self, cell: Cell, extend: bool) -> bool {
        let Some(line) = self.line_of(cell) else {
            return false;
        };
        if !extend || self.anchor.and_then(|a| self.line_of(a)).is_none() {
            self.anchor_line = Some(line);
            self.anchor = Some(cell)
        }
        self.selected = Some(cell);
        self.grid.selected = Some(line);
        self.grid.rows.reveal(line);
        true
    }
    pub fn selection(&self) -> Option<(Cell, Cell)> {
        let focus = self.selected?;
        self.line_of(focus)?;
        let anchor = self
            .anchor
            .filter(|a| self.line_of(*a).is_some())
            .unwrap_or(focus);
        Some((anchor, focus))
    }
    /// Route arrows, Home, End and page keys from the host. Skip headings.
    pub fn navigate(&mut self, key: NamedKey, extend: bool) -> Option<Cell> {
        use NamedKey::*;
        if !matches!(
            key,
            ArrowLeft | ArrowRight | ArrowUp | ArrowDown | Home | End | PageUp | PageDown
        ) {
            return None;
        }
        let mut line = self
            .grid
            .selected
            .or_else(|| self.lines.iter().position(|l| matches!(l, Line::Item(_))))?;
        let mut col = self.selected.map_or(0, |c| c.column);
        let last = self.headers.len() - 1;
        if self.grid.selected.is_some() {
            match key {
                Home => col = 0,
                End => col = last,
                ArrowLeft => col = col.saturating_sub(1),
                ArrowRight => col = (col + 1).min(last),
                _ => {
                    let distance = if matches!(key, PageUp | PageDown) {
                        self.grid.rows.visible(0).len().saturating_sub(1).max(1)
                    } else {
                        1
                    };
                    if matches!(key, ArrowUp | PageUp) {
                        let dest = line.saturating_sub(distance);
                        line = (0..=dest)
                            .rev()
                            .find(|&i| self.row_at(i).is_some())
                            .or_else(|| (dest..line).find(|&i| self.row_at(i).is_some()))
                            .unwrap_or(line);
                    } else {
                        let dest = (line + distance).min(self.lines.len() - 1);
                        line = (dest..self.lines.len())
                            .find(|&i| self.row_at(i).is_some())
                            .or_else(|| (line..=dest).rev().find(|&i| self.row_at(i).is_some()))
                            .unwrap_or(line);
                    }
                }
            }
        }
        let cell = Cell {
            row: self.row_at(line)?,
            column: col,
        };
        self.select(cell, extend);
        Some(cell)
    }
    /// Tab-separated rows. Quoted fields escape double quotes by doubling them.
    pub fn copy_tsv(&self) -> Option<String> {
        let (a, b) = self.selection()?;
        let (i, j) = (self.line_of(a)?, self.line_of(b)?);
        let mut output = String::new();
        let mut first = true;
        for line in &self.lines[i.min(j)..=i.max(j)] {
            let Line::Item(row) = line else { continue };
            if !first {
                output.push('\n')
            }
            first = false;
            for (index, text) in self.rows[*row].1[a.column.min(b.column)..=a.column.max(b.column)]
                .iter()
                .enumerate()
            {
                if index != 0 {
                    output.push('\t')
                }
                if text.contains(['\t', '\n', '\r', '"']) || text.is_empty() {
                    output.push('"');
                    output.push_str(&text.replace('"', "\"\""));
                    output.push('"');
                } else {
                    output.push_str(text)
                }
            }
        }
        Some(output)
    }
    /// Validate the whole rectangle before editing. Resolve the row permutation
    /// once, then reapply any active sort, filter or grouping after the last write.
    pub fn paste_tsv(&mut self, start: Cell, input: &str) -> Result<usize, String> {
        let first = self
            .line_of(start)
            .ok_or("paste requires a visible start cell")?;
        let matrix = parse(input)?;
        let width = matrix[0].len();
        if width > self.headers.len() - start.column || matrix.iter().any(|row| row.len() != width)
        {
            return Err("paste width mismatch".into());
        }
        let targets: Vec<_> = self.lines[first..]
            .iter()
            .filter_map(|l| match l {
                Line::Item(i) => Some(*i),
                _ => None,
            })
            .take(matrix.len())
            .collect();
        if targets.len() != matrix.len() {
            return Err("paste exceeds visible rows".into());
        }
        let mut changed = 0;
        let mut refresh = false;
        for (row, values) in targets.into_iter().zip(matrix) {
            for (j, value) in values.into_iter().enumerate() {
                let col = start.column + j;
                if self.rows[row].1[col] != value {
                    self.rows[row].1[col] = value;
                    changed += 1;
                    refresh |= self.affects_order(col);
                }
            }
        }
        if refresh {
            self.rebuild()
        }
        Ok(changed)
    }
    pub(super) fn affects_order(&self, col: usize) -> bool {
        !self.filter.is_empty()
            || self.group == Some(col)
            || self.grid.sort.is_some_and(|(i, _)| i == col)
    }
}
fn parse(input: &str) -> Result<Vec<Vec<String>>, String> {
    let mut chars = input.chars().peekable();
    let mut rows = vec![];
    let mut row = vec![];
    loop {
        let mut field = String::new();
        if chars.next_if_eq(&'"').is_some() {
            loop {
                match chars.next() {
                    Some('"') if chars.next_if_eq(&'"').is_some() => field.push('"'),
                    Some('"') => break,
                    Some(c) => field.push(c),
                    None => return Err("unterminated quoted field".into()),
                }
            }
        } else {
            while let Some(c) = chars.next_if(|c| !matches!(c, '\t' | '\n' | '\r')) {
                field.push(c)
            }
        }
        row.push(field);
        match chars.next() {
            Some('\t') => continue,
            Some(c @ ('\r' | '\n')) => {
                if c == '\r' {
                    chars.next_if_eq(&'\n');
                }
                rows.push(std::mem::take(&mut row));
                if chars.peek().is_none() {
                    break;
                }
            }
            None => {
                rows.push(row);
                break;
            }
            _ => return Err("invalid character after closing quote".into()),
        }
    }
    Ok(rows)
}

#[test]
fn rectangular_paste_follows_sorted_ids_and_validates_before_mutation() {
    let mut t = Table::new(
        &["A", "B"],
        vec![
            (1, vec!["B".into(), "1".into()]),
            (2, vec!["A".into(), "2".into()]),
        ],
        22.,
    )
    .unwrap();
    t.query("", None, Some((0, true))).unwrap();
    let a = Cell { row: 2, column: 0 };
    assert!(t.select(a, false));
    t.navigate(NamedKey::ArrowRight, true);
    t.navigate(NamedKey::ArrowDown, true);
    assert_eq!(t.copy_tsv().unwrap(), "A\t2\nB\t1");
    for bad in ["x\ty\nz", "x\ny\nz", "x\ty\tz", "\"oops"] {
        assert!(t.paste_tsv(a, bad).is_err());
        assert_eq!(t.get(a), Some("A"));
    }
    assert_eq!(
        t.paste_tsv(a, "Z\t\"a\tb\"\r\nC\t\"quote\"\"\nline\"\r\n")
            .unwrap(),
        4
    );
    assert_eq!(t.get(a), Some("Z"));
    assert_eq!(t.copy_tsv().unwrap(), "C\t\"quote\"\"\nline\"\nZ\t\"a\tb\"");
}
