//! CSS layout properties. Context-dependent units are resolved before this step.
use std::str::FromStr;
use taffy::{Overflow, prelude::*};

pub(crate) fn defaults() -> Style {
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

fn overflow(s: &str) -> Result<Overflow, String> {
    // Taffy Scroll with zero reserved gutter has the sizing behavior of auto.
    if s == "auto" {
        Ok(Overflow::Scroll)
    } else {
        parse(s)
    }
}

pub(crate) fn set(l: &mut Style, key: &str, v: &str) -> Result<bool, String> {
    let v = v.trim();
    match key {
        "display" => l.display = parse(v)?,
        "box-sizing" => l.box_sizing = parse(v)?,
        "direction" => l.direction = parse(v)?,
        "position" => l.position = parse(v)?,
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
