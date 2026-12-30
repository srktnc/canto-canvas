//! Direct row/cell tables. Measure each row as a non-shrinking flex line, then
//! lay it out on the same explicit track list as its siblings.
use taffy::prelude::*;

#[derive(Debug, Default, Clone, Copy, PartialEq)]
pub struct Table {
    container: bool,
    row: bool,
    caption: bool,
    collapsed: bool,
    fixed: bool,
    spacing: [f32; 2],
}

impl Table {
    pub fn is_table(self) -> bool {
        self.container
    }

    pub fn display(&mut self, style: &mut Style, value: &str) -> Result<(), String> {
        style.display = match value {
            "table" | "table-cell" | "table-caption" => Display::Block,
            "table-row" => Display::Flex,
            _ => super::parse(value)?,
        };
        self.container = value == "table";
        self.row = value == "table-row";
        self.caption = value == "table-caption";
        Ok(())
    }

    pub fn is_caption(self) -> bool {
        self.caption
    }
    pub fn collapse(&mut self, value: &str) -> Result<(), String> {
        self.collapsed = match value {
            "collapse" => true,
            "separate" => false,
            _ => return Err(format!("invalid border-collapse {value}")),
        };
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

pub fn arrange_table(
    tree: &mut TaffyTree<usize>,
    parent: NodeId,
    table: Table,
    restore: &mut Vec<NodeId>,
) {
    arrange_spans(tree, parent, table, restore, |_| (false, 1, 1));
}

/// Each metadata tuple identifies captions, column span and row span.
pub fn arrange_spans(
    tree: &mut TaffyTree<usize>,
    parent: NodeId,
    table: Table,
    restore: &mut Vec<NodeId>,
    metadata: impl Fn(usize) -> (bool, usize, usize),
) {
    let meta = |n| metadata(*tree.get_node_context(n).unwrap());
    let [x, y] = if table.collapsed {
        [0., 0.]
    } else {
        table.spacing
    };
    let nodes = in_flow(tree, parent)
        .into_iter()
        .filter(|&n| !meta(n).0)
        .collect::<Vec<_>>();
    let mut occupied = Vec::<usize>::new();
    let mut heights = vec![0f32; nodes.len()];
    let mut spanning = false;
    let mut rows = Vec::new();
    for (i, &row) in nodes.iter().enumerate() {
        let mut col = 0;
        let mut cells = Vec::new();
        for node in in_flow(tree, row) {
            let (_, cols, lines) = meta(node);
            let cols = cols.clamp(1, 1000);
            let lines = lines.clamp(1, nodes.len() - i);
            while let Some(index) = occupied
                .iter()
                .skip(col)
                .take(cols)
                .position(|&end| end > i)
            {
                col += index + 1;
            }
            if col + cols >= i16::MAX as usize {
                return;
            }
            occupied.resize(occupied.len().max(col + cols), 0);
            occupied[col..col + cols].fill(i + lines);
            let h =
                (tree.unrounded_layout(node).size.height - y * (lines - 1) as f32) / lines as f32;
            for v in &mut heights[i..i + lines] {
                *v = v.max(h);
            }
            spanning |= lines > 1;
            cells.push((node, col, cols, lines));
            col += cols;
        }
        rows.push((row, cells));
    }
    let count = occupied.len();
    if count == 0 {
        return;
    }
    let layout = tree.unrounded_layout(parent);
    let available = (layout.content_box_width() - x * (count + 1) as f32).max(0.);
    let mut widths = vec![0f32; count];
    let mut specified = vec![false; count];
    for (i, (_, cells)) in rows.iter().enumerate() {
        if table.fixed && i > 0 {
            break;
        }
        for &(node, col, cols, _) in cells {
            let definite = !tree.style(node).unwrap().size.width.is_auto();
            if !table.fixed || definite {
                let used =
                    (tree.unrounded_layout(node).size.width - x * (cols - 1) as f32) / cols as f32;
                for k in col..col + cols {
                    widths[k] = widths[k].max(used);
                    specified[k] |= definite;
                }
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
    for (i, (row, cells)) in rows.into_iter().enumerate() {
        let mut style = tree.style(row).unwrap().clone();
        style.display = Display::Grid;
        style.gap.width = length(x);
        style.align_items = AlignItems::STRETCH;
        style.grid_template_columns = widths.iter().copied().map(length).collect();
        if spanning {
            style.grid_template_rows = vec![length(heights[i])];
            style.size.height = length(heights[i]);
        }
        tree.set_style(row, style).unwrap();
        restore.push(row);
        for (cell, col, cols, lines) in cells {
            let mut style = tree.style(cell).unwrap().clone();
            style.grid_column = Line {
                start: line((col + 1) as i16),
                end: span(cols as u16),
            };
            style.grid_row = Line {
                start: line(1),
                end: span(1),
            };
            if lines > 1 {
                style.align_self = Some(AlignSelf::START);
                style.size.height =
                    length(heights[i..i + lines].iter().sum::<f32>() + y * (lines - 1) as f32);
            }
            style.size.width = auto();
            style.min_size.width = length(0.);
            style.justify_self = Some(AlignSelf::STRETCH);
            tree.set_style(cell, style).unwrap();
            restore.push(cell);
        }
    }
}
