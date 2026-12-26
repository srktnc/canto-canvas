//! Direct row/cell tables. Measure each row as a non-shrinking flex line, then
//! lay it out on the same explicit track list as its siblings.
use taffy::prelude::*;

#[derive(Debug, Default, Clone, Copy, PartialEq)]
pub(crate) struct Table {
    container: bool,
    row: bool,
    fixed: bool,
    spacing: [f32; 2],
}

impl Table {
    pub fn is_table(self) -> bool {
        self.container
    }

    pub fn display(&mut self, style: &mut Style, value: &str) -> Result<(), String> {
        style.display = match value {
            "table" | "table-cell" => Display::Block,
            "table-row" => Display::Flex,
            _ => super::parse(value)?,
        };
        self.container = value == "table";
        self.row = value == "table-row";
        Ok(())
    }

    pub fn finish(self, style: &mut Style) {
        if self.row {
            style.flex_direction = FlexDirection::Row;
            style.flex_wrap = FlexWrap::NoWrap;
        }
    }

    pub fn layout(&mut self, value: &str) -> Result<(), String> {
        self.fixed = match value {
            "auto" => false,
            "fixed" => true,
            _ => return Err(format!("invalid table layout: {value}")),
        };
        Ok(())
    }

    pub fn spacing(&mut self, value: &str) -> Result<(), String> {
        let (x, y) = super::pair(value, |word| {
            super::nonnegative(word.strip_suffix("px").unwrap_or(word))
        })?;
        self.spacing = [x, y];
        Ok(())
    }
}

fn in_flow(tree: &TaffyTree<usize>, parent: NodeId) -> Vec<NodeId> {
    tree.children(parent)
        .unwrap()
        .into_iter()
        .filter(|node| {
            let style = tree.style(*node).unwrap();
            style.display != Display::None && !style.position.is_out_of_flow()
        })
        .collect()
}

pub(crate) fn arrange_table(
    tree: &mut TaffyTree<usize>,
    parent: NodeId,
    table: Table,
    restore: &mut Vec<NodeId>,
) {
    let rows = in_flow(tree, parent)
        .into_iter()
        .map(|row| (row, in_flow(tree, row)))
        .collect::<Vec<_>>();
    let count = rows
        .iter()
        .map(|(_, cells)| cells.len())
        .max()
        .unwrap_or_default();
    if count == 0 {
        return;
    }
    let [x, y] = table.spacing;
    let layout = tree.unrounded_layout(parent);
    let available = (layout.content_box_width() - x * (count + 1) as f32).max(0.);
    let mut widths = vec![0f32; count];
    let mut specified = vec![false; count];
    for (i, (_, cells)) in rows.iter().enumerate() {
        if table.fixed && i > 0 {
            break;
        }
        for (col, node) in cells.iter().enumerate() {
            let definite = !tree.style(*node).unwrap().size.width.is_auto();
            if !table.fixed || definite {
                widths[col] = widths[col].max(tree.unrounded_layout(*node).size.width);
                specified[col] |= definite;
            }
        }
    }
    let flexible = specified.iter().filter(|fixed| !**fixed).count();
    let extra = (available - widths.iter().sum::<f32>()).max(0.)
        / if flexible == 0 { count } else { flexible } as f32;
    for (width, fixed) in widths.iter_mut().zip(specified) {
        if !fixed || flexible == 0 {
            *width += extra;
        }
    }
    let mut style = tree.style(parent).unwrap().clone();
    style.display = Display::Flex;
    style.flex_direction = FlexDirection::Column;
    style.gap.height = length(y);
    style.align_items = AlignItems::STRETCH;
    style.padding.left = length(layout.padding.left + x);
    style.padding.right = length(layout.padding.right + x);
    style.padding.top = length(layout.padding.top + y);
    style.padding.bottom = length(layout.padding.bottom + y);
    tree.set_style(parent, style).unwrap();
    restore.push(parent);
    for (row, cells) in rows {
        let mut style = tree.style(row).unwrap().clone();
        style.display = Display::Grid;
        style.gap.width = length(x);
        style.align_items = AlignItems::STRETCH;
        style.grid_template_columns = widths.iter().copied().map(length).collect();
        tree.set_style(row, style).unwrap();
        restore.push(row);
        for cell in cells {
            let mut style = tree.style(cell).unwrap().clone();
            style.size.width = auto();
            style.min_size.width = length(0.);
            style.justify_self = Some(AlignSelf::STRETCH);
            tree.set_style(cell, style).unwrap();
            restore.push(cell);
        }
    }
}
