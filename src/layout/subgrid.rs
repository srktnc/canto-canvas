//! Resolve spans after Taffy's placement pass, in parent-before-child order.
use super::Flow;
use taffy::{DetailedGridTracksInfo, DetailedLayoutInfo, prelude::*, util::MaybeResolve};

fn tracks(
    parent: &DetailedGridTracksInfo,
    start: u16,
    end: u16,
    inset: [f32; 2],
    gap: Option<f32>,
    reverse: bool,
) -> (
    Vec<GridTemplateComponent<String>>,
    Vec<Vec<String>>,
    LengthPercentage,
) {
    let start = usize::from(start) - 1;
    let end = usize::from(end) - 1;
    let span = &parent.positions[start..end];
    let parent_gap = span.windows(2).next().map_or(0., |pair| {
        (pair[1].start - pair[0].end)
            .max(pair[0].start - pair[1].end)
            .max(0.)
    });
    let gap = gap.unwrap_or(parent_gap);
    // Changing the gutter moves both adjacent edges equally about the shared line.
    let adjust = (parent_gap - gap) / 2.;
    let mut sizes: Vec<_> = span
        .iter()
        .enumerate()
        .map(|(i, track)| {
            let before = if i == 0 { -inset[0] } else { adjust };
            let after = if i + 1 == span.len() {
                -inset[1]
            } else {
                adjust
            };
            length((track.end - track.start + before + after).max(0.))
        })
        .collect();
    let mut names: Vec<_> = (start..=end)
        .map(|i| parent.names_for_line(i).to_vec())
        .collect();
    if reverse {
        sizes.reverse();
        names.reverse();
    }
    (sizes, names, length(gap))
}

pub(crate) fn resolve_subgrid(
    tree: &TaffyTree<usize>,
    parent: NodeId,
    child: NodeId,
    item: usize,
    flow: Flow,
) -> Option<Style> {
    let DetailedLayoutInfo::Grid(grid) = tree.detailed_layout_info(parent) else {
        return None;
    };
    let placement = grid.items.get(item)?;
    let mut style = tree.style(child).unwrap().clone();
    let l = tree.unrounded_layout(child);
    if flow.subgrid_columns {
        let rtl = tree.style(parent).unwrap().direction.is_rtl();
        let mut inset = [
            l.border.left + l.padding.left + l.margin.left,
            l.border.right + l.padding.right + l.margin.right,
        ];
        if rtl {
            inset.reverse();
        }
        let gap = flow.column_gap_specified.then(|| {
            style
                .gap
                .width
                .maybe_resolve(l.content_box_width(), |_, _| 0.)
                .unwrap()
        });
        (
            style.grid_template_columns,
            style.grid_template_column_names,
            style.gap.width,
        ) = tracks(
            &grid.columns,
            placement.column_start,
            placement.column_end,
            inset,
            gap,
            rtl != style.direction.is_rtl(),
        );
    }
    if flow.subgrid_rows {
        let inset = [
            l.border.top + l.padding.top + l.margin.top,
            l.border.bottom + l.padding.bottom + l.margin.bottom,
        ];
        let gap = flow.row_gap_specified.then(|| {
            style
                .gap
                .height
                .maybe_resolve(l.content_box_height(), |_, _| 0.)
                .unwrap()
        });
        (
            style.grid_template_rows,
            style.grid_template_row_names,
            style.gap.height,
        ) = tracks(
            &grid.rows,
            placement.row_start,
            placement.row_end,
            inset,
            gap,
            false,
        );
    }
    Some(style)
}
