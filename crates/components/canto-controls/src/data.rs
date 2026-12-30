//! Native panel adapters for virtual grids and trees.
use super::{DataGrid, Panel, Rect, contains};
pub use canto_data_grid::Cell;
use canto_editor_view::Editor;
pub use canto_tree_view::Item;

pub struct Table(canto_data_grid::Table);
impl std::ops::Deref for Table {
    type Target = canto_data_grid::Table;
    fn deref(&self) -> &Self::Target {
        &self.0
    }
}
impl std::ops::DerefMut for Table {
    fn deref_mut(&mut self) -> &mut Self::Target {
        &mut self.0
    }
}
impl Table {
    pub fn new(
        headers: &[&str],
        rows: Vec<(u64, Vec<String>)>,
        height: f32,
    ) -> Result<Self, String> {
        canto_data_grid::Table::new(headers, rows, height).map(Self)
    }
    pub fn editor(&self, cell: Cell) -> Option<Editor> {
        Some(Editor::new(self.get(cell)?, false))
    }

    pub fn draw(&mut self, panel: &mut Panel<'_>, id: u64, area: Rect) -> Option<Cell> {
        self.0.render(panel, id, area)
    }
}
impl canto_data_grid::GridView for Panel<'_> {
    fn grid_columns(
        &mut self,
        id: u64,
        area: Rect,
        headers: &[String],
        grid: &mut DataGrid,
        columns: (usize, usize, usize),
        cell: impl FnMut(usize, usize) -> String,
    ) {
        Panel::grid_columns(self, id, area, headers, grid, columns, cell)
    }
    fn highlight(&mut self, rect: Rect) {
        self.fill(
            rect,
            0.,
            super::Color {
                a: 0.24,
                ..self.theme.accent
            },
        );
    }
    fn click(&self) -> Option<(u64, usize)> {
        self.state.click
    }
    fn pointer_x(&self) -> f32 {
        self.state.pointer.0
    }
    fn extend_selection(&self) -> bool {
        self.state.shift
    }
}
pub struct Tree(canto_tree_view::Tree);
impl std::ops::Deref for Tree {
    type Target = canto_tree_view::Tree;
    fn deref(&self) -> &Self::Target {
        &self.0
    }
}
impl std::ops::DerefMut for Tree {
    fn deref_mut(&mut self) -> &mut Self::Target {
        &mut self.0
    }
}
impl Tree {
    pub fn new(roots: Vec<Item>, height: f32) -> Result<Self, String> {
        canto_tree_view::Tree::new(roots, height).map(Self)
    }
    pub fn draw(&mut self, panel: &mut Panel<'_>, area: Rect) -> Option<u64> {
        self.0.render(panel, area)
    }
}
impl canto_tree_view::TreeView for Panel<'_> {
    fn tree_row(
        &mut self,
        id: u64,
        rect: Rect,
        depth: usize,
        label: &str,
        branch: Option<&mut bool>,
        selected: bool,
    ) -> bool {
        Panel::tree_row(self, id, rect, depth, label, branch, selected)
    }
    fn drop_target(&self, rect: Rect) -> Option<(u64, bool)> {
        let (source, 0) = self.state.drag? else {
            return None;
        };
        contains(rect, self.state.pointer).then_some((source, self.state.down.is_none()))
    }
    fn indicate_drop(&mut self, rect: Rect) {
        self.fill(Rect::new(rect.x, rect.y, rect.w, 2.), 0., self.theme.accent);
    }
    fn extend_selection(&self) -> bool {
        self.state.shift
    }
}
#[test]
#[ignore = "requires a GPU"]
fn pinned_columns_preserve_original_sort_and_selection() {
    use crate::Widgets;
    use canto_events::Pointer;
    use canto_gpu::Gpu;
    use canto_paint::{Canvas, viewport};
    let (g, _) = Gpu::new(&wgpu::Instance::default(), None);
    let mut c = Canvas::new(&g);
    let target = viewport(&g, &mut c, "grid", 300, 160).unwrap();
    let mut table = Table::new(
        &["ID", "hidden", "C", "D"],
        vec![
            (0, ["a", "x", "b", "z"].map(String::from).into()),
            (1, ["b", "y", "c", "a"].map(String::from).into()),
        ],
        25.,
    )
    .unwrap();
    assert!(table.set_columns(1, 2..4));
    assert!(!table.set_columns(0, 2..2));
    let mut w = Widgets::default();
    let mut draw = |x, y| {
        w.pointer(x, y, Pointer::Down);
        w.pointer(x, y, Pointer::Up);
        let mut activated = None;
        c.frame(&g, &target, 1., |c, r| {
            activated = w.draw(c, r, |p| table.draw(p, 1, r));
        });
        activated
    };
    draw(0., 0.);
    assert_eq!(draw(150., 46.), Some(Cell { row: 0, column: 2 }));
    draw(250., 20.);
    assert_eq!(draw(10., 46.), Some(Cell { row: 1, column: 0 }));
}
