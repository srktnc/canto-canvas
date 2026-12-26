//! Fragment block containers at child boundaries. Use Taffy for both passes so
//! descendants, overflow and hit testing see the actual column width and origin.
use super::Flow;
use taffy::{prelude::*, util::MaybeResolve};

#[derive(Debug, Clone, Copy, Default, PartialEq)]
enum Break {
    #[default]
    Auto,
    Avoid,
    Column,
}

fn boundary(s: &str) -> Result<Break, String> {
    match s {
        "auto" => Ok(Break::Auto),
        "avoid" | "avoid-column" => Ok(Break::Avoid),
        "column" => Ok(Break::Column),
        _ => Err(format!("invalid column break: {s}")),
    }
}

#[derive(Debug, Default, Clone, Copy, PartialEq)]
pub(crate) struct Columns {
    count: Option<usize>,
    width: Option<f32>,
    sequential: bool,
    span: bool,
    before: Break,
    after: Break,
}

fn count(s: &str) -> Result<usize, String> {
    s.parse::<usize>()
        .ok()
        .filter(|n| *n > 0)
        .ok_or_else(|| format!("invalid column count: {s}"))
}

fn width(s: &str) -> Result<f32, String> {
    let n = super::nonnegative(s.strip_suffix("px").ok_or("expected column length")?)?;
    if n == 0. {
        return Err("column-width must be positive".into());
    }
    Ok(n.max(1.))
}

impl Columns {
    pub fn active(self) -> bool {
        self.width.is_some() || self.count.is_some()
    }

    pub fn set(&mut self, key: &str, v: &str) -> Result<bool, String> {
        match key {
            "columns" => {
                let mut words = v.split_whitespace();
                let a = words.next().ok_or("missing columns")?;
                let b = words.next().unwrap_or("auto");
                if words.next().is_some() {
                    return Err("expected column width and/or count".into());
                }
                let (w, n) = if a.ends_with("px") || (a == "auto" && !b.ends_with("px")) {
                    (a, b)
                } else {
                    (b, a)
                };
                let w = (w != "auto").then(|| width(w)).transpose()?;
                let n = (n != "auto").then(|| count(n)).transpose()?;
                self.width = w;
                self.count = n;
            }
            "column-width" => self.width = (v != "auto").then(|| width(v)).transpose()?,
            "column-count" => self.count = (v != "auto").then(|| count(v)).transpose()?,
            "column-fill" => {
                self.sequential = match v {
                    "auto" => true,
                    "balance" | "balance-all" => false,
                    _ => return Err(format!("invalid column fill: {v}")),
                }
            }
            "column-span" => {
                self.span = match v {
                    "all" => true,
                    "none" => false,
                    _ => return Err(format!("invalid column span: {v}")),
                }
            }
            "break-before" => self.before = boundary(v)?,
            "break-after" => self.after = boundary(v)?,
            _ => return Ok(false),
        }
        Ok(true)
    }
}

struct Item {
    node: NodeId,
    span: bool,
    before: Break,
    height: f32,
    top: f32,
}

pub(crate) struct ColumnLayout {
    parent: NodeId,
    count: usize,
    limit: Option<f32>,
    sequential: bool,
    items: Vec<Item>,
}

impl ColumnLayout {
    pub fn prepare(
        tree: &mut TaffyTree<usize>,
        parent: NodeId,
        flow: Flow,
        em: f32,
        child_style: impl Fn(usize) -> Columns,
    ) -> Self {
        let layout = tree.unrounded_layout(parent);
        let width = layout.content_box_width();
        let mut style = tree.style(parent).unwrap().clone();
        let limit = (!style.size.height.is_auto()).then(|| layout.content_box_height());
        let gap = if flow.column_gap_specified {
            style.gap.width.maybe_resolve(width, |_, _| 0.).unwrap()
        } else {
            em
        };
        let columns = flow.columns;
        let fit = columns
            .width
            .map_or(usize::MAX, |w| ((width + gap) / (w + gap)).floor() as usize);
        // Keep hostile counts bounded and grid line numbers representable.
        let count = columns.count.unwrap_or(usize::MAX).min(fit).clamp(1, 1000);
        let column = ((width - gap * (count - 1) as f32) / count as f32).max(0.);
        style.display = Display::Grid;
        style.grid_template_columns = vec![length(column); count];
        style.grid_auto_columns = vec![length(column)];
        style.grid_template_column_names.clear();
        style.grid_template_row_names.clear();
        style.grid_template_areas = None;
        style.grid_auto_rows = vec![auto()];
        style.grid_template_rows.clear();
        style.gap = Size {
            width: length(gap),
            height: zero(),
        };
        style.align_content = AlignContent::START;
        style.justify_content = JustifyContent::START;
        tree.set_style(parent, style).unwrap();
        let mut items = Vec::new();
        let mut previous = Break::Auto;
        for node in tree.children(parent).unwrap() {
            let mut child = tree.style(node).unwrap().clone();
            if child.display == Display::None || child.position.is_out_of_flow() {
                continue;
            }
            let props = child_style(*tree.get_node_context(node).unwrap());
            let before = match (previous, props.before) {
                (Break::Column, _) | (_, Break::Column) => Break::Column,
                (Break::Avoid, _) | (_, Break::Avoid) => Break::Avoid,
                _ => Break::Auto,
            };
            previous = props.after;
            child.grid_column = line(1);
            if props.span {
                child.grid_column.end = line(-1);
            }
            child.grid_row = line(1);
            child.align_self = Some(AlignSelf::START);
            child.justify_self = Some(AlignSelf::STRETCH);
            tree.set_style(node, child).unwrap();
            items.push(Item {
                node,
                span: props.span,
                before,
                height: 0.,
                top: 0.,
            });
        }
        Self {
            parent,
            count,
            limit,
            sequential: columns.sequential,
            items,
        }
    }

    pub fn arrange(&mut self, tree: &mut TaffyTree<usize>) {
        for item in &mut self.items {
            let l = tree.unrounded_layout(item.node);
            item.top = l.margin.top;
            item.height = (l.size.height + l.margin.top + l.margin.bottom).max(0.);
        }
        let mut row = 1i16;
        let mut left = &self.items[..];
        while let Some(first) = left.first() {
            if first.span {
                place(tree, first, row, 1, 0.);
                left = &left[1..];
            } else {
                let end = left.iter().position(|item| item.span).unwrap_or(left.len());
                let (run, rest) = left.split_at(end);
                let groups = run
                    .chunk_by(|_, b| b.before == Break::Avoid)
                    .map(|group| (group, group.iter().map(|item| item.height).sum::<f32>()))
                    .collect::<Vec<_>>();
                let height = if self.sequential && rest.is_empty() {
                    self.limit.unwrap_or(f32::INFINITY)
                } else {
                    balanced_height(&groups, self.count).min(self.limit.unwrap_or(f32::INFINITY))
                };
                distribute(&groups, height, |item, col, y| {
                    place(tree, item, row, col, y)
                });
                left = rest;
            }
            row = row.saturating_add(1);
        }
    }

    pub fn nodes(&self) -> impl Iterator<Item = NodeId> + '_ {
        std::iter::once(self.parent).chain(self.items.iter().map(|item| item.node))
    }
}

fn place(tree: &mut TaffyTree<usize>, item: &Item, row: i16, col: usize, y: f32) {
    let mut child = tree.style(item.node).unwrap().clone();
    child.grid_column.start = line(col.min(1000) as i16);
    child.grid_row = line(row);
    child.margin.top = length(y + item.top);
    tree.set_style(item.node, child).unwrap();
}

fn distribute(
    groups: &[(&[Item], f32)],
    height: f32,
    mut put: impl FnMut(&Item, usize, f32),
) -> usize {
    let mut column = 1;
    let mut y = 0.;
    for (index, (group, h)) in groups.iter().enumerate() {
        if index > 0 && (group[0].before == Break::Column || y + h > height) {
            column += 1;
            y = 0.;
        }
        for item in *group {
            put(item, column, y);
            y += item.height;
        }
    }
    column
}

// The required number of columns is monotone in the available height.
fn balanced_height(groups: &[(&[Item], f32)], count: usize) -> f32 {
    let mut low = groups.iter().map(|(_, h)| *h).fold(0., f32::max);
    let mut high = groups.iter().map(|(_, h)| *h).sum::<f32>();
    for _ in 0..24 {
        let mid = (low + high) * 0.5;
        if distribute(groups, mid, |_, _, _| {}) <= count {
            high = mid;
        } else {
            low = mid;
        }
    }
    high
}
