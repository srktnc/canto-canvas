//! UI-independent models for composite controls and multi-window workspaces.
use canto_core::{Rect, virtual_list::VirtualList};
mod docking;
pub use docking::{DockLayout, DockView, DockWindows, NodeRef, Placement};
use std::{
    io,
    path::{Path, PathBuf},
};

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Date {
    pub year: i32,
    pub month: i32,
    pub day: i32,
}
impl Date {
    pub fn days_in_month(&self) -> i32 {
        match self.month {
            4 | 6 | 9 | 11 => 30,
            2 if self.year % 400 == 0 || (self.year % 4 == 0 && self.year % 100 != 0) => 29,
            2 => 28,
            _ => 31,
        }
    }
}

#[derive(Default, Clone, Copy, Debug, PartialEq, serde::Serialize, serde::Deserialize)]
pub enum Dock {
    #[default]
    Left,
    Right,
    Top,
    Bottom,
}
impl Dock {
    pub fn vertical(self) -> bool {
        matches!(self, Self::Top | Self::Bottom)
    }
    pub fn reversed(self) -> bool {
        matches!(self, Self::Right | Self::Bottom)
    }
    pub fn parts(self, r: Rect, fraction: f32) -> (Rect, Rect, Rect) {
        let axis = if self.vertical() { r.h } else { r.w };
        let span = (axis - 10.).max(0.);
        let n = span * fraction.clamp(0.1, 0.9);
        let split = if self.reversed() { span - n } else { n };
        let rect = |offset, size| {
            if self.vertical() {
                Rect {
                    y: r.y + offset,
                    h: size,
                    ..r
                }
            } else {
                Rect {
                    x: r.x + offset,
                    w: size,
                    ..r
                }
            }
        };
        let a = rect(0., split);
        let b = rect(split + 10., span - split);
        let divider = rect(split, 10.);
        if self.reversed() {
            (b, a, divider)
        } else {
            (a, b, divider)
        }
    }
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
#[derive(Debug)]
pub struct Entry {
    pub path: PathBuf,
    pub directory: bool,
    pub bytes: u64,
}
/// Directory listing without writing, deleting or launching files. Inspect
/// `Entry::path` before using it. Symbolic links are not traversed as directories.
pub struct FileExplorer {
    pub directory: PathBuf,
    pub entries: Vec<Entry>,
    pub grid: DataGrid,
}
impl FileExplorer {
    pub fn open(path: impl AsRef<Path>) -> io::Result<Self> {
        let directory = path.as_ref().to_path_buf();
        let mut entries = Vec::new();
        for item in std::fs::read_dir(&directory)? {
            let item = item?;
            let meta = item.metadata()?;
            entries.push(Entry {
                path: item.path(),
                directory: meta.is_dir(),
                bytes: meta.len(),
            });
        }
        entries.sort_by(|a, b| b.directory.cmp(&a.directory).then(a.path.cmp(&b.path)));
        let grid = DataGrid::new(entries.len(), 36.);
        Ok(Self {
            directory,
            entries,
            grid,
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn calendar_and_dock() {
        let date = Date {
            year: 2000,
            month: 2,
            day: 1,
        };
        assert_eq!(date.days_in_month(), 29);
        assert_eq!(Date { year: 1900, ..date }.days_in_month(), 28);
        let area = Rect::new(0., 0., 400., 200.);
        let (panel, body, divider) = Dock::Right.parts(area, 0.25);
        assert_eq!(panel.x, body.w + divider.w);
        assert_eq!(panel.x + panel.w, 400.);
    }
    #[test]
    fn directory_listing_and_sort_requests() {
        let files = FileExplorer::open(env!("CARGO_MANIFEST_DIR")).unwrap();
        assert!(files.entries.iter().any(|i| i.path.ends_with("Cargo.toml")));
        let mut grid = DataGrid::new(200, 30.);
        grid.sort_by(1);
        assert_eq!(grid.sort, Some((1, true)));
        grid.sort_by(1);
        assert_eq!(grid.sort, Some((1, false)));
    }
}
