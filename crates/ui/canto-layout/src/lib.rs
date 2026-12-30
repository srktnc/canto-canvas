//! CSS layout properties. Context-dependent units are resolved before this step.
use std::str::FromStr;
mod table;
pub use table::{Table, arrange_spans, arrange_table};
mod columns;
pub use columns::{ColumnLayout, Columns};
mod subgrid;
pub use subgrid::{intrinsic_tracks, resolve_subgrid};

/// Values Taffy cannot distinguish after parsing (notably normal vs zero gap).
#[derive(Debug, Default, Clone, Copy, PartialEq)]
pub struct Flow {
    pub columns: columns::Columns,
    pub table: table::Table,
    pub subgrid_columns: bool,
    pub subgrid_rows: bool,
    pub column_gap_specified: bool,
    pub row_gap_specified: bool,
}

use taffy::{
    GridAutoTracks, GridTemplateArea, GridTemplateAreas, GridTemplateTracks, Overflow, prelude::*,
};

pub fn defaults() -> Style {
    // Canto containers have always defaulted to non-shrinking columns.
    Style {
        flex_direction: FlexDirection::Column,
        flex_shrink: 0.,
        ..Style::default()
    }
}

fn parse<T: FromStr>(s: &str) -> Result<T, String> {
    s.parse().map_err(|_| format!("invalid layout value: {s}"))
}

fn nonnegative(s: &str) -> Result<f32, String> {
    let n: f32 = parse(s)?;
    if n.is_finite() && n >= 0. {
        Ok(n)
    } else {
        Err(format!("expected a non-negative number: {s}"))
    }
}

// Unitless lengths (including zero) retain the engine's original px semantics.
fn distance<T: FromLength + FromPercent>(s: &str, signed: bool) -> Result<T, String> {
    let n: f32 = parse(
        s.strip_suffix('%')
            .or_else(|| s.strip_suffix("px"))
            .unwrap_or(s),
    )?;
    if !n.is_finite() || (!signed && n < 0.) {
        return Err(format!("invalid length: {s}"));
    }
    Ok(if s.ends_with('%') {
        percent(n / 100.)
    } else {
        length(n)
    })
}

fn offset(s: &str) -> Result<LengthPercentageAuto, String> {
    if s == "auto" {
        Ok(auto())
    } else {
        distance(s, true)
    }
}

fn spacing(s: &str) -> Result<LengthPercentage, String> {
    distance(s, false)
}

fn limit(s: &str) -> Result<LengthPercentageAuto, String> {
    if s == "auto" {
        Ok(auto())
    } else {
        distance(s, false)
    }
}

fn dimension(s: &str) -> Result<Dimension, String> {
    match s {
        "auto" | "min-content" | "max-content" | "fit-content" | "stretch" => parse(s),
        _ if s.starts_with("fit-content(") => parse(s),
        _ => distance(s, false),
    }
}

fn ratio(s: &str) -> Result<Option<f32>, String> {
    if s == "auto" {
        return Ok(None);
    }
    let (width, height) = s.split_once('/').unwrap_or((s, "1"));
    let n = nonnegative(width.trim())? / nonnegative(height.trim())?;
    if n > 0. && n.is_finite() {
        Ok(Some(n))
    } else {
        Err(format!("invalid aspect ratio: {s}"))
    }
}

fn sides<T: Copy>(s: &str, decode: fn(&str) -> Result<T, String>) -> Result<Rect<T>, String> {
    let mut words = s.split_whitespace();
    let top = decode(words.next().ok_or("empty shorthand")?)?;
    let right = words.next().map(decode).transpose()?.unwrap_or(top);
    let bottom = words.next().map(decode).transpose()?.unwrap_or(top);
    let left = words.next().map(decode).transpose()?.unwrap_or(right);
    if words.next().is_some() {
        return Err(format!("too many sides: {s}"));
    }
    Ok(Rect {
        top,
        right,
        bottom,
        left,
    })
}

fn pair<T: Copy>(s: &str, decode: fn(&str) -> Result<T, String>) -> Result<(T, T), String> {
    let mut words = s.split_whitespace();
    let first = decode(words.next().ok_or("empty pair")?)?;
    let second = words.next().map(decode).transpose()?.unwrap_or(first);
    if words.next().is_some() {
        return Err(format!("expected one or two values: {s}"));
    }
    Ok((first, second))
}

// A place axis can consist of a safety modifier and an alignment keyword.
fn place<T: Copy>(s: &str, decode: fn(&str) -> Result<T, String>) -> Result<(T, T), String> {
    let s = s.trim();
    let mut spans = s.split_whitespace();
    let head = spans.next().ok_or("empty alignment")?;
    if matches!(head, "safe" | "unsafe" | "first" | "last") {
        spans.next().ok_or("missing alignment keyword")?;
    }
    let Some(second) = spans.next() else {
        let both = decode(s)?;
        return Ok((both, both));
    };
    let index = second.as_ptr() as usize - s.as_ptr() as usize;
    Ok((decode(s[..index].trim_end())?, decode(&s[index..])?))
}

fn overflow(s: &str) -> Result<Overflow, String> {
    // Taffy Scroll with zero reserved gutter has the sizing behavior of auto.
    if s == "auto" {
        Ok(Overflow::Scroll)
    } else {
        parse(s)
    }
}

fn gap(s: &str) -> Result<LengthPercentage, String> {
    if s == "normal" {
        Ok(zero())
    } else {
        spacing(s)
    }
}

fn self_alignment(s: &str) -> Result<Option<AlignSelf>, String> {
    if s == "auto" {
        Ok(None)
    } else {
        parse(s).map(Some)
    }
}

fn basis(s: &str) -> Result<Dimension, String> {
    if s == "content" {
        parse(s)
    } else {
        dimension(s)
    }
}

fn flex_values(s: &str) -> Result<(f32, f32, Dimension), String> {
    match s {
        "none" => return Ok((0., 0., auto())),
        "auto" => return Ok((1., 1., auto())),
        "initial" => return Ok((0., 1., auto())),
        "" => return Err("missing flex value".into()),
        _ => (),
    }
    let (mut grow, mut shrink, mut size) = (None, None, None);
    for word in s.split_whitespace() {
        if word.parse::<f32>().is_ok() && shrink.is_none() {
            if grow.is_none() {
                grow = Some(nonnegative(word)?)
            } else {
                shrink = Some(nonnegative(word)?)
            }
        } else if size.is_none() && (word == "0" || word.parse::<f32>().is_err()) {
            size = Some(basis(word)?);
        } else {
            return Err(format!("invalid flex: {s}"));
        }
    }
    Ok((
        grow.unwrap_or(1.),
        shrink.unwrap_or(1.),
        size.unwrap_or_else(|| percent(0.)),
    ))
}

fn flex_flow(s: &str) -> Result<(FlexDirection, FlexWrap), String> {
    let (mut direction, mut wrap) = (None, None);
    for word in s.split_whitespace() {
        if let Ok(dir) = word.parse::<FlexDirection>()
            && direction.is_none()
        {
            direction = Some(dir);
        } else if wrap.is_none() {
            wrap = Some(parse(word)?)
        } else {
            return Err(format!("invalid flex-flow: {s}"));
        }
    }
    if direction.is_none() && wrap.is_none() {
        return Err("empty flex-flow".into());
    }
    Ok((
        direction.unwrap_or(FlexDirection::Row),
        wrap.unwrap_or(FlexWrap::NoWrap),
    ))
}

// Taffy's grid parser requires a unit even for zero (notably minmax(0,1fr)).
fn tracks(s: &str) -> Result<String, String> {
    let mut out = String::with_capacity(s.len());
    for part in s.split_inclusive(['(', ')', ',', ' ', '\n', '\t']) {
        let word = part.trim_end_matches(['(', ')', ',', ' ', '\n', '\t']);
        if word.starts_with('-') && word.as_bytes().get(1).is_some_and(u8::is_ascii_digit) {
            return Err(format!("negative grid track {word}"));
        }
        out.push_str(word);
        if word == "0" {
            out.push_str("px");
        }
        out.push_str(&part[word.len()..]);
    }
    Ok(out)
}

// [auto-flow && dense?] followed by an optional implicit track list.
fn implicit_tracks(s: &str) -> Option<(bool, &str)> {
    let s = s.trim();
    let (flow, rest) = s.split_once(char::is_whitespace).unwrap_or((s, ""));
    let rest = rest.trim_start();
    let (second, tracks) = rest.split_once(char::is_whitespace).unwrap_or((rest, ""));
    match (flow, second) {
        ("dense", "auto-flow") | ("auto-flow", "dense") => Some((true, tracks.trim_start())),
        ("auto-flow", _) => Some((false, rest)),
        _ => None,
    }
}

fn template(s: &str) -> Result<GridTemplateTracks<String, GridTemplateComponent<String>>, String> {
    if matches!(s, "none" | "subgrid") {
        return Ok(GridTemplateTracks::default());
    }
    parse(&tracks(s)?)
}

fn placement(s: &str) -> Result<GridPlacement, String> {
    let p = parse(s.trim())?;
    if p == GridPlacement::Span(0) {
        return Err(format!("invalid grid span {s}"));
    }
    Ok(p)
}

fn implicit(start: &GridPlacement) -> GridPlacement {
    if matches!(start, GridPlacement::NamedLine(_, 0)) {
        start.clone()
    } else {
        GridPlacement::Auto
    }
}

fn grid_line(s: &str) -> Result<Line<GridPlacement>, String> {
    let (first, end) = s.split_once('/').map_or((s, None), |(a, b)| (a, Some(b)));
    let start = placement(first)?;
    let end = match end {
        Some(v) => placement(v)?,
        None => implicit(&start),
    };
    Ok(Line { start, end })
}

fn grid_area(s: &str) -> Result<(Line<GridPlacement>, Line<GridPlacement>), String> {
    let mut parts = s.split('/').map(placement);
    let row = parts.next().ok_or("missing row")??;
    let col = parts.next().transpose()?.unwrap_or_else(|| implicit(&row));
    let bottom = parts.next().transpose()?.unwrap_or_else(|| implicit(&row));
    let right = parts.next().transpose()?.unwrap_or_else(|| implicit(&col));
    if parts.next().is_some() {
        return Err(format!("invalid grid area: {s}"));
    }
    Ok((
        Line {
            start: row,
            end: bottom,
        },
        Line {
            start: col,
            end: right,
        },
    ))
}

fn areas(s: &str) -> Result<Option<GridTemplateAreas<String>>, String> {
    if s == "none" {
        return Ok(None);
    }
    let mut p = cssparser::Parser::new(s);
    let mut names = std::collections::BTreeMap::new();
    let (mut row_count, mut column_count) = (0u16, 0u16);
    while !p.is_exhausted() {
        let row = p
            .expect_string()
            .map_err(|_| "grid-template-areas requires quoted rows")?;
        row_count = row_count
            .checked_add(1)
            .filter(|n| *n < u16::MAX)
            .ok_or("too many grid rows")?;
        let mut cols = 0u16;
        for word in row.split_whitespace() {
            cols = cols
                .checked_add(1)
                .filter(|n| *n < u16::MAX)
                .ok_or("too many grid columns")?;
            if word.trim_matches('.').is_empty() {
                continue;
            }
            if word.contains('.') {
                return Err(format!("invalid grid area name: {word}"));
            }
            let (area, count) = names.entry(word.to_string()).or_insert_with(|| {
                (
                    GridTemplateArea {
                        name: word.into(),
                        row_start: row_count,
                        row_end: row_count + 1,
                        column_start: cols,
                        column_end: cols + 1,
                    },
                    0usize,
                )
            });
            area.column_start = area.column_start.min(cols);
            area.column_end = area.column_end.max(cols + 1);
            area.row_end = row_count + 1;
            *count += 1;
        }
        if cols == 0 || (column_count != 0 && column_count != cols) {
            return Err("grid rows must be nonempty and equally wide".into());
        }
        column_count = cols;
    }
    if row_count == 0 {
        return Err("missing grid template areas".into());
    }
    let mut areas = Vec::new();
    for (area, count) in names.into_values() {
        if count
            != usize::from(area.row_end - area.row_start)
                * usize::from(area.column_end - area.column_start)
        {
            return Err(format!("grid area {} must be rectangular", area.name));
        }
        areas.push(area);
    }
    Ok(Some(GridTemplateAreas {
        areas,
        row_count,
        column_count,
    }))
}

// Canto currently lays out horizontal scripts. Inline direction follows
// computed direction, block direction is top to bottom.
fn logical_edges<T: Copy>(
    edges: &mut Rect<T>,
    rtl: bool,
    axis: &str,
    v: &str,
    decode: fn(&str) -> Result<T, String>,
) -> Result<bool, String> {
    let (line, side) = axis.split_once('-').unwrap_or((axis, ""));
    let (start, end) = match line {
        "block" => (&mut edges.top, &mut edges.bottom),
        "inline" if rtl => (&mut edges.right, &mut edges.left),
        "inline" => (&mut edges.left, &mut edges.right),
        _ => return Ok(false),
    };
    match side {
        "" => (*start, *end) = pair(v, decode)?,
        "start" => *start = decode(v)?,
        "end" => *end = decode(v)?,
        _ => return Ok(false),
    }
    Ok(true)
}

#[cfg(test)]
fn set(l: &mut Style, key: &str, v: &str) -> Result<bool, String> {
    apply(l, &mut Flow::default(), key, v)
}

pub fn apply(l: &mut Style, flow: &mut Flow, key: &str, v: &str) -> Result<bool, String> {
    let v = v.trim();
    if flow.columns.set(key, v)? {
        return Ok(true);
    }
    let key = match key {
        "grid-gap" => "gap",
        "grid-row-gap" => "row-gap",
        "grid-column-gap" => "column-gap",
        "overflow-inline" => "overflow-x",
        "overflow-block" => "overflow-y",
        "inline-size" => "width",
        "block-size" => "height",
        "min-inline-size" => "min-width",
        "min-block-size" => "min-height",
        "max-inline-size" => "max-width",
        "max-block-size" => "max-height",
        _ => key,
    };
    if let Some((name, axis)) = key.split_once('-')
        && (axis.starts_with("inline") || axis.starts_with("block"))
    {
        let rtl = l.direction.is_rtl();
        return match name {
            "padding" => logical_edges(&mut l.padding, rtl, axis, v, spacing),
            "margin" => logical_edges(&mut l.margin, rtl, axis, v, offset),
            "inset" => logical_edges(&mut l.inset, rtl, axis, v, offset),
            _ => Ok(false),
        };
    }
    match key {
        "display" => flow.table.display(l, v)?,
        "table-layout" => flow.table.layout(v)?,
        "border-collapse" => flow.table.collapse(v)?,
        "border-spacing" => flow.table.spacing(v)?,
        "box-sizing" => l.box_sizing = parse(v)?,
        "direction" => l.direction = parse(v)?,
        "position" => l.position = parse(v)?,
        "float" | "clear" => {
            let value = match v {
                "inline-start" if l.direction.is_rtl() => "right",
                "inline-end" if l.direction.is_rtl() => "left",
                "inline-start" => "left",
                "inline-end" => "right",
                _ => v,
            };
            if key == "float" {
                l.float = parse(value)?
            } else {
                l.clear = parse(value)?
            }
        }
        "scrollbar-width" => {
            l.scrollbar_width = match v {
                "none" => 0.,
                "thin" => 6.,
                "auto" => 12.,
                _ => return Err(format!("invalid scrollbar width {v}")),
            }
        }
        "inset" => l.inset = sides(v, offset)?,
        "top" => l.inset.top = offset(v)?,
        "right" => l.inset.right = offset(v)?,
        "bottom" => l.inset.bottom = offset(v)?,
        "left" => l.inset.left = offset(v)?,
        "width" => l.size.width = dimension(v)?,
        "height" => l.size.height = dimension(v)?,
        "min-width" => l.min_size.width = limit(v)?,
        "min-height" => l.min_size.height = limit(v)?,
        "max-width" => l.max_size.width = if v == "none" { auto() } else { limit(v)? },
        "max-height" => l.max_size.height = if v == "none" { auto() } else { limit(v)? },
        "aspect-ratio" => l.aspect_ratio = ratio(v)?,
        "margin" => l.margin = sides(v, offset)?,
        "margin-top" => l.margin.top = offset(v)?,
        "margin-right" => l.margin.right = offset(v)?,
        "margin-bottom" => l.margin.bottom = offset(v)?,
        "margin-left" => l.margin.left = offset(v)?,
        "padding" => l.padding = sides(v, spacing)?,
        "padding-top" => l.padding.top = spacing(v)?,
        "padding-right" => l.padding.right = spacing(v)?,
        "padding-bottom" => l.padding.bottom = spacing(v)?,
        "padding-left" => l.padding.left = spacing(v)?,
        "overflow" => (l.overflow.x, l.overflow.y) = pair(v, overflow)?,
        "overflow-x" => l.overflow.x = overflow(v)?,
        "overflow-y" => l.overflow.y = overflow(v)?,
        "gap" => {
            (l.gap.height, l.gap.width) = pair(v, gap)?;
            (flow.row_gap_specified, flow.column_gap_specified) =
                pair(v, |word| Ok(word != "normal"))?;
        }
        "row-gap" => {
            l.gap.height = gap(v)?;
            flow.row_gap_specified = v != "normal";
        }
        "column-gap" => {
            l.gap.width = gap(v)?;
            flow.column_gap_specified = v != "normal";
        }
        "flex-direction" => l.flex_direction = parse(v)?,
        "flex-wrap" => l.flex_wrap = parse(v)?,
        "flex-flow" => (l.flex_direction, l.flex_wrap) = flex_flow(v)?,
        "flex-grow" => l.flex_grow = nonnegative(v)?,
        "flex-shrink" => l.flex_shrink = nonnegative(v)?,
        "flex-basis" => l.flex_basis = basis(v)?,
        "flex" => (l.flex_grow, l.flex_shrink, l.flex_basis) = flex_values(v)?,
        "align-items" => l.align_items = parse(v)?,
        "justify-items" => l.justify_items = parse(v)?,
        "place-items" => (l.align_items, l.justify_items) = place(v, parse)?,
        "align-content" => l.align_content = parse(v)?,
        "justify-content" => l.justify_content = parse(v)?,
        "place-content" => (l.align_content, l.justify_content) = place(v, parse)?,
        "align-self" => l.align_self = self_alignment(v)?,
        "justify-self" => l.justify_self = self_alignment(v)?,
        "place-self" => (l.align_self, l.justify_self) = place(v, self_alignment)?,
        "grid" | "grid-template" => {
            let v = if v == "none" { "none / none" } else { v };
            let (rows, cols) = v.split_once('/').ok_or("expected grid rows / columns")?;
            let mut explicit = [rows, cols];
            if key == "grid" {
                l.grid_auto_columns.clear();
                l.grid_auto_rows.clear();
                l.grid_auto_flow = Default::default();
                let mut implicit = false;
                for (axis, side) in explicit.iter_mut().enumerate() {
                    if let Some((dense, track)) = implicit_tracks(side) {
                        if implicit {
                            return Err("grid requires one explicit axis".into());
                        }
                        implicit = true;
                        *side = "none";
                        let mode = match (axis, dense) {
                            (0, true) => "row dense",
                            (0, false) => "row",
                            (_, true) => "column dense",
                            (_, false) => "column",
                        };
                        l.grid_auto_flow = parse(mode)?;
                        if !track.is_empty() {
                            let tracks = parse::<GridAutoTracks>(&tracks(track)?)?.0;
                            if axis == 0 {
                                l.grid_auto_rows = tracks;
                            } else {
                                l.grid_auto_columns = tracks;
                            }
                        }
                    }
                }
            }
            apply(l, flow, "grid-template-rows", explicit[0])?;
            apply(l, flow, "grid-template-columns", explicit[1])?;
            l.grid_template_areas = None;
        }
        "grid-template-columns" => {
            let t = template(v)?;
            flow.subgrid_columns = v == "subgrid";
            l.grid_template_columns = t.tracks;
            l.grid_template_column_names = t.line_names;
        }
        "grid-template-rows" => {
            let t = template(v)?;
            flow.subgrid_rows = v == "subgrid";
            l.grid_template_rows = t.tracks;
            l.grid_template_row_names = t.line_names;
        }
        "grid-template-areas" => l.grid_template_areas = areas(v)?,
        "grid-auto-flow" => l.grid_auto_flow = parse(v)?,
        "grid-auto-rows" => l.grid_auto_rows = parse::<GridAutoTracks>(&tracks(v)?)?.0,
        "grid-auto-columns" => l.grid_auto_columns = parse::<GridAutoTracks>(&tracks(v)?)?.0,
        "grid-column" => l.grid_column = grid_line(v)?,
        "grid-row" => l.grid_row = grid_line(v)?,
        "grid-row-start" => l.grid_row.start = placement(v)?,
        "grid-column-start" => l.grid_column.start = placement(v)?,
        "grid-row-end" => l.grid_row.end = placement(v)?,
        "grid-column-end" => l.grid_column.end = placement(v)?,
        "grid-area" => (l.grid_row, l.grid_column) = grid_area(v)?,
        _ => return Ok(false),
    }
    Ok(true)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn rules(rows: &[(&str, &str)]) -> Style {
        let mut l = defaults();
        for &(key, v) in rows {
            assert!(set(&mut l, key, v).unwrap(), "{key}");
        }
        l
    }

    #[test]
    fn physical_edges_and_longhand_overrides() {
        let l = rules(&[
            ("margin", "-2px auto 5% 0"),
            ("padding", "1px 2px 3px"),
            ("padding-left", "4px"),
            ("overflow", "clip auto"),
            ("aspect-ratio", "16 / 9"),
        ]);
        assert_eq!(
            l.margin,
            Rect {
                top: length(-2.),
                right: auto(),
                bottom: percent(0.05_f32),
                left: length(0.)
            }
        );
        assert_eq!(
            l.padding,
            Rect {
                top: length(1.),
                right: length(2.),
                bottom: length(3.),
                left: length(4.)
            }
        );
        assert_eq!(l.overflow.x, Overflow::Clip);
        assert_eq!(l.overflow.y, Overflow::Scroll);
        assert_eq!(l.aspect_ratio, Some(16. / 9.));
    }
    #[test]
    fn positioned_sizes_respect_min_max_and_content_box() {
        let mut tree = TaffyTree::<()>::new();
        let root = rules(&[
            ("width", "300px"),
            ("height", "100px"),
            ("position", "relative"),
        ]);
        let item = rules(&[
            ("position", "absolute"),
            ("inset", "10px auto auto 10%"),
            ("width", "50%"),
            ("max-width", "100px"),
            ("height", "10px"),
            ("min-height", "20px"),
            ("box-sizing", "content-box"),
            ("padding", "5px"),
        ]);
        let child = tree.new_leaf(item).unwrap();
        let root = tree.new_with_children(root, &[child]).unwrap();
        tree.compute_layout(root, Size::MAX_CONTENT).unwrap();
        let layout = tree.layout(child).unwrap();
        assert_eq!((layout.location.x, layout.location.y), (30., 10.));
        assert_eq!((layout.size.width, layout.size.height), (110., 30.));
    }

    #[test]
    fn flex_wrap_uses_correct_row_and_column_gaps() {
        let container = rules(&[
            ("display", "flex"),
            ("width", "130px"),
            ("flex-flow", "wrap row"),
            ("gap", "6px 10px"),
            ("align-items", "center"),
        ]);
        let item = rules(&[("flex", "1 0 60px"), ("height", "20px")]);
        let mut tree = TaffyTree::<()>::new();
        let children = (0..3)
            .map(|_| tree.new_leaf(item.clone()).unwrap())
            .collect::<Vec<_>>();
        let root = tree.new_with_children(container, &children).unwrap();
        tree.compute_layout(root, Size::MAX_CONTENT).unwrap();
        assert_eq!(tree.layout(children[1]).unwrap().location.x, 70.);
        let last = tree.layout(children[2]).unwrap();
        assert_eq!((last.location.y, last.size.width), (26., 130.));
        assert_eq!(flex_values("2").unwrap(), (2., 1., percent(0.)));
        assert_eq!(flex_values("none").unwrap(), (0., 0., auto()));
        assert!(flex_values("2 1 -3%").is_err());
    }

    #[test]
    fn named_areas_and_repeated_tracks() {
        let container = rules(&[
            ("display", "grid"),
            ("width", "340px"),
            ("grid-template-columns", "repeat(3, minmax(0,1fr))"),
            ("grid-template-rows", "20px 80px"),
            ("gap", "10px"),
            ("grid-template-areas", r#""head head head" "nav body body""#),
        ]);
        let mut tree = TaffyTree::<()>::new();
        let body = tree.new_leaf(rules(&[("grid-area", "body")])).unwrap();
        let head = tree
            .new_leaf(rules(&[("grid-row", "1"), ("grid-column", "1 / span 3")]))
            .unwrap();
        let root = tree.new_with_children(container, &[body, head]).unwrap();
        tree.compute_layout(root, Size::MAX_CONTENT).unwrap();
        assert_eq!(tree.layout(head).unwrap().size.width, 340.);
        let layout = tree.layout(body).unwrap();
        assert_eq!(
            (layout.location.x, layout.location.y, layout.size.width),
            (117., 30., 223.)
        );
        assert!(areas(r#""a a" "b a""#).is_err());
        assert!(grid_line("span 0").is_err());
    }

    #[test]
    fn validate_lengths_and_preserve_unknown_keys() {
        let mut l = defaults();
        for (key, value) in [
            ("width", "NaN"),
            ("padding", "-10%"),
            ("aspect-ratio", "2 / 0"),
            ("inset", "0 0 0 0 0"),
            ("overflow", "hidden x"),
        ] {
            assert!(set(&mut l, key, value).is_err(), "{key}: {value}");
        }
        assert!(!set(&mut l, "color", "red").unwrap());
    }
}
