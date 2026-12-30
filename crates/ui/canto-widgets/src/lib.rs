//! UI-independent models for composite controls and multi-window workspaces.
#[cfg(test)]
use canto_core::Rect;
use canto_core::virtual_list::VirtualList;
pub use canto_docking::{Dock, DockLayout, DockView, DockWindows, NodeRef, Placement};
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
