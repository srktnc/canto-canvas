//! Physical scroll snap geometry. Logical edges follow the resolved direction.
use super::Style;
use crate::paint::Rect;

#[derive(Default, Clone, Copy, PartialEq, Eq)]
enum Align {
    #[default]
    None,
    Start,
    Center,
    End,
}
#[derive(Default)]
pub(super) struct Scroll {
    axes: [bool; 2],
    mandatory: bool,
    align: [Align; 2],
    stop: bool,
    padding: [f32; 4],
    margin: [f32; 4],
}
fn spacing(
    style: &mut [f32; 4],
    key: &str,
    value: &str,
    rtl: bool,
    negative: bool,
) -> Result<bool, String> {
    let vals = value
        .split_whitespace()
        .map(|v| {
            if !negative && v == "auto" {
                return Ok(0.);
            }
            let n = v
                .strip_suffix("px")
                .unwrap_or(v)
                .parse::<f32>()
                .map_err(|_| format!("invalid scroll length {v}"))?;
            if !n.is_finite() || (!negative && n < 0.) {
                return Err(format!("invalid scroll length {v}"));
            }
            Ok(n)
        })
        .collect::<Result<Vec<_>, _>>()?;
    let (start, end) = if rtl { (1, 3) } else { (3, 1) };
    match (key, vals.as_slice()) {
        ("", [a]) => *style = [*a; 4],
        ("", [y, x]) => *style = [*y, *x, *y, *x],
        ("", [t, x, b]) => *style = [*t, *x, *b, *x],
        ("", [t, r, b, l]) => *style = [*t, *r, *b, *l],
        ("-inline", [a]) => {
            style[1] = *a;
            style[3] = *a
        }
        ("-inline", [a, b]) => {
            style[start] = *a;
            style[end] = *b
        }
        ("-block", [a]) => {
            style[0] = *a;
            style[2] = *a
        }
        ("-block", [a, b]) => {
            style[0] = *a;
            style[2] = *b
        }
        ("-inline-start", [a]) => style[start] = *a,
        ("-inline-end", [a]) => style[end] = *a,
        ("-top" | "-block-start", [a]) => style[0] = *a,
        ("-right", [a]) => style[1] = *a,
        ("-bottom" | "-block-end", [a]) => style[2] = *a,
        ("-left", [a]) => style[3] = *a,
        _ => return Err(format!("invalid scroll edge declaration {key}: {value}")),
    }
    Ok(true)
}

impl Style {
    pub(super) fn set_scroll(&mut self, key: &str, value: &str) -> Result<bool, String> {
        let scroll = &mut self.scroll;
        match key {
            "scroll-behavior" => {
                self.smooth = match value {
                    "smooth" => true,
                    "auto" => false,
                    _ => return Err("invalid scroll behavior".into()),
                }
            }
            "scroll-snap-align" => {
                let mut words = value.split_whitespace();
                let align = |s| match s {
                    "start" => Ok(Align::Start),
                    "center" => Ok(Align::Center),
                    "end" => Ok(Align::End),
                    "none" => Ok(Align::None),
                    _ => Err("invalid snap alignment"),
                };
                let y = align(words.next().ok_or("missing snap alignment")?)?;
                let x = words.next().map(align).transpose()?.unwrap_or(y);
                if words.next().is_some() {
                    return Err("invalid snap alignment".into());
                }
                scroll.align = [x, y];
            }
            "scroll-snap-stop" => {
                scroll.stop = match value {
                    "always" => true,
                    "normal" => false,
                    _ => return Err("invalid snap stop".into()),
                }
            }
            "scroll-snap-type" => {
                let mut parts = value.split_whitespace();
                scroll.axes = match parts.next() {
                    Some("none") => [false, false],
                    Some("x" | "inline") => [true, false],
                    Some("y" | "block") => [false, true],
                    Some("both") => [true, true],
                    _ => return Err("invalid snap axis".into()),
                };
                scroll.mandatory = match parts.next() {
                    Some("mandatory") => true,
                    Some("proximity") | None => false,
                    _ => return Err("invalid snap mode".into()),
                };
                if parts.next().is_some() {
                    return Err("invalid snap syntax".into());
                }
            }
            _ => {
                let rtl = self.layout.direction.is_rtl();
                if let Some(s) = key.strip_prefix("scroll-padding") {
                    return spacing(&mut scroll.padding, s, value, rtl, false);
                }
                if let Some(s) = key.strip_prefix("scroll-margin") {
                    return spacing(&mut scroll.margin, s, value, rtl, true);
                }
                return Ok(false);
            }
        }
        Ok(true)
    }
    /// Select the closest reachable position. A mandatory wheel step must be
    /// able to escape its current snap point even for a small trackpad delta.
    pub fn snap<'a>(
        &self,
        viewport: Rect,
        current: (f32, f32),
        next: (f32, f32),
        limit: (f32, f32),
        children: impl Iterator<Item = (&'a Style, Rect)>,
    ) -> (f32, f32) {
        let mode = &self.scroll;
        if !mode.axes[0] && !mode.axes[1] {
            return next;
        }
        let mut target = [next.0, next.1];
        let current = [current.0, current.1];
        let limit = [limit.0, limit.1];
        let mut best = [f32::INFINITY; 2];
        let mut barrier = [f32::INFINITY; 2];
        for (style, r) in children {
            if style.layout.display == taffy::Display::None {
                continue;
            }
            for i in 0..2 {
                let align = style.scroll.align[i];
                let sign = ([next.0, next.1][i] - current[i]).signum();
                if !mode.axes[i] || align == Align::None || current[i] == [next.0, next.1][i] {
                    continue;
                }
                let (lo, hi, offset, length, extent) = if i == 0 {
                    (3, 1, r.x - viewport.x, r.w, viewport.w)
                } else {
                    (0, 2, r.y - viewport.y, r.h, viewport.h)
                };
                let a = offset - style.scroll.margin[lo] - mode.padding[lo];
                let b = offset + length + style.scroll.margin[hi] - extent + mode.padding[hi];
                let rtl = i == 0 && self.layout.direction.is_rtl();
                let goal = [next.0, next.1][i];
                let position = if a < b {
                    goal.clamp(a, b)
                } else {
                    match align {
                        Align::Center => (a + b) * 0.5,
                        Align::Start if !rtl => a,
                        Align::End if rtl => a,
                        _ => b,
                    }
                }
                .clamp(0., limit[i]);
                let step = (position - current[i]) * sign;
                if step <= 0.001 {
                    continue;
                }
                if style.scroll.stop && step <= (goal - current[i]).abs() {
                    barrier[i] = barrier[i].min(step)
                }
                let d = (position - goal).abs();
                if d < best[i] && (mode.mandatory || d <= extent * 0.15) {
                    best[i] = d;
                    target[i] = position
                }
            }
        }
        for i in 0..2 {
            if barrier[i].is_finite() {
                target[i] = current[i] + barrier[i] * ([next.0, next.1][i] - current[i]).signum()
            }
        }
        (target[0], target[1])
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn snap_stops_and_padding() {
        let mut parent = Style::default();
        parent
            .set_scroll("scroll-snap-type", "y mandatory")
            .unwrap();
        parent
            .set_scroll("scroll-padding-block-start", "6px")
            .unwrap();
        let mut tile = Style::default();
        tile.set_scroll("scroll-snap-align", "start").unwrap();
        tile.set_scroll("scroll-margin-top", "4px").unwrap();
        let snap = |tile: &Style, y: f32| {
            parent.snap(
                Rect::new(0., 0., 100., 100.),
                (0., 0.),
                (0., y),
                (0., 300.),
                [0., 100., 200.]
                    .into_iter()
                    .map(|y| (tile, Rect::new(0., y, 100., 90.))),
            )
        };
        assert_eq!(snap(&tile, 12.).1, 90.);
        assert_eq!(snap(&tile, 210.).1, 190.);
        tile.set_scroll("scroll-snap-stop", "always").unwrap();
        assert_eq!(snap(&tile, 210.).1, 90.);
    }
}
