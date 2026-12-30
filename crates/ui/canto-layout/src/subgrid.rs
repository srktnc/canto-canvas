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

pub fn resolve_subgrid(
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

/// Transfer definite contributions of single-track subgrid items back to an
/// explicit parent track. Repeated, implicit and multi-span tracks retain the
/// regular placement algorithm. Values are recomputed from authored inputs.
pub fn intrinsic_tracks(
    tree: &TaffyTree<usize>,
    parent: NodeId,
    flow: impl Fn(usize) -> Flow,
) -> Option<Style> {
    let DetailedLayoutInfo::Grid(grid) = tree.detailed_layout_info(parent) else {
        return None;
    };
    let mut result = tree.style(parent).unwrap().clone();
    let mut changed = false;
    let mut column_min = vec![0f32; result.grid_template_columns.len()];
    let mut row_min = vec![0f32; result.grid_template_rows.len()];
    let in_flow = |node: &NodeId| {
        let s = tree.style(*node).unwrap();
        s.display != Display::None && !s.position.is_out_of_flow()
    };
    for (node, area) in tree
        .children(parent)
        .unwrap()
        .into_iter()
        .filter(in_flow)
        .zip(&grid.items)
    {
        let sub = flow(*tree.get_node_context(node).unwrap());
        if !(sub.subgrid_rows || sub.subgrid_columns) {
            continue;
        }
        let DetailedLayoutInfo::Grid(inner) = tree.detailed_layout_info(node) else {
            continue;
        };
        for columns in [true, false] {
            let (start, end, tracks, outer, enabled) = if columns {
                (
                    area.column_start,
                    area.column_end,
                    &mut result.grid_template_columns,
                    &grid.columns,
                    sub.subgrid_columns,
                )
            } else {
                (
                    area.row_start,
                    area.row_end,
                    &mut result.grid_template_rows,
                    &grid.rows,
                    sub.subgrid_rows,
                )
            };
            if !enabled
                || outer.negative_implicit_tracks != 0
                || tracks
                    .iter()
                    .any(|t| matches!(t, GridTemplateComponent::Repeat(_)))
            {
                continue;
            }
            let flip = columns && result.direction != tree.style(node).unwrap().direction;
            let span = usize::from(end - start);
            let minima = if columns {
                &mut column_min
            } else {
                &mut row_min
            };
            for (cell, placement) in tree
                .children(node)
                .unwrap()
                .into_iter()
                .filter(in_flow)
                .zip(&inner.items)
            {
                let style = tree.style(cell).unwrap();
                let size = tree.unrounded_layout(cell).size;
                let (a, b, dim, used) = if columns {
                    (
                        placement.column_start,
                        placement.column_end,
                        style.size.width,
                        size.width,
                    )
                } else {
                    (
                        placement.row_start,
                        placement.row_end,
                        style.size.height,
                        size.height,
                    )
                };
                if b - a != 1 || usize::from(a) > span || dim.is_auto() {
                    continue;
                }
                let axis = if flip {
                    span - usize::from(a)
                } else {
                    usize::from(a) - 1
                };
                if let Some(value) = minima.get_mut(usize::from(start) - 1 + axis) {
                    *value = value.max(used);
                }
            }
        }
    }
    for (tracks, minima, outer) in [
        (&mut result.grid_template_columns, column_min, &grid.columns),
        (&mut result.grid_template_rows, row_min, &grid.rows),
    ] {
        for ((track, minimum), used) in tracks.iter_mut().zip(minima).zip(&outer.positions) {
            if let GridTemplateComponent::Single(track) = track
                && track.min.is_intrinsic()
                && track.max.is_intrinsic()
                && minimum > (used.end - used.start).abs()
            {
                track.min = length(minimum);
                changed = true;
            }
        }
    }
    changed.then_some(result)
}
