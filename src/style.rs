use crate::motion::{Transform, scalar};
use crate::paint::{Align, Color};
use taffy::prelude::*;

pub(crate) struct Style {
    pub layout: taffy::Style,
    pub bg: Option<Color>,
    pub opacity: f32,
    pub transform: Transform,
    pub hover: Option<Color>,
    pub checked: Option<Color>,
    pub border: Option<Color>,
    pub radius: f32,
    pub size: f32,
    pub weight: f32,
    pub serif: bool,
    pub color: Color,
    pub align: Align,
}
impl Default for Style {
    fn default() -> Self {
        Self {
            layout: taffy::Style {
                flex_direction: FlexDirection::Column,
                flex_shrink: 0.,
                ..Default::default()
            },
            bg: None,
            opacity: 1.,
            transform: Transform::default(),
            hover: None,
            checked: None,
            border: None,
            radius: 0.,
            size: 14.,
            weight: 450.,
            serif: false,
            color: Color::white(),
            align: Align::Left,
        }
    }
}

type Rule<'a> = (&'a str, Vec<(&'a str, &'a str)>);
pub(crate) struct Sheet<'a>(Vec<Rule<'a>>);
impl<'a> Sheet<'a> {
    pub fn parse(mut css: &'a str) -> Result<Self, String> {
        let mut rules = vec![];
        while !css.trim().is_empty() {
            css = css.trim_start();
            if let Some(comment) = css.strip_prefix("/*") {
                css = comment.split_once("*/").ok_or("unclosed comment")?.1;
                continue;
            }
            let (selector, rest) = css.split_once('{').ok_or("expected {")?;
            let (body, rest) = rest.split_once('}').ok_or("expected }")?;
            let selector = selector.trim();
            let base = selector.split_once(':').map_or(selector, |(s, _)| s);
            if selector.contains(':')
                && !selector.ends_with(":hover")
                && !selector.ends_with(":checked")
            {
                return Err(format!("unsupported selector {selector}"));
            }
            if base.is_empty() || base.contains([' ', ',', ':', '{']) {
                return Err(format!("invalid selector {selector}"));
            }
            let mut props = vec![];
            let mut check = Style::default();
            for entry in body.split(';').map(str::trim).filter(|s| !s.is_empty()) {
                let (k, v) = entry
                    .split_once(':')
                    .ok_or_else(|| format!("bad declaration {entry}"))?;
                if selector != base && k.trim() != "background" {
                    return Err("only background can change with state".into());
                }
                check.set(k.trim(), v.trim())?;
                props.push((k.trim(), v.trim()));
            }
            rules.push((selector, props));
            css = rest;
        }
        rules.sort_by_key(|(s, _)| {
            if s.starts_with('#') {
                2
            } else if s.starts_with('.') {
                1
            } else {
                0
            }
        });
        Ok(Self(rules))
    }

    pub fn resolve(&self, tag: &str, id: &str, classes: &str) -> Result<Style, String> {
        let mut style = Style::default();
        for (selector, props) in &self.0 {
            let (selector, state) = selector.split_once(':').unwrap_or((selector, ""));
            if selector == tag
                || selector.strip_prefix('#') == Some(id)
                || classes
                    .split_whitespace()
                    .any(|class| selector.strip_prefix('.') == Some(class))
            {
                for &(k, v) in props {
                    match state {
                        "hover" => style.hover = Some(color(v)?),
                        "checked" => style.checked = Some(color(v)?),
                        _ => style.set(k, v)?,
                    }
                }
            }
        }
        Ok(style)
    }
}

fn number(s: &str) -> Result<f32, String> {
    s.trim_end_matches("px")
        .parse::<f32>()
        .ok()
        .filter(|x| x.is_finite() && *x >= 0.)
        .ok_or_else(|| format!("invalid length {s}"))
}
fn color(s: &str) -> Result<Color, String> {
    if s.starts_with('#')
        && matches!(s.len(), 7 | 9)
        && s[1..].bytes().all(|b| b.is_ascii_hexdigit())
    {
        Ok(Color::hex(s))
    } else {
        Err(format!("invalid color {s}"))
    }
}
impl Style {
    fn set(&mut self, key: &str, v: &str) -> Result<(), String> {
        let l = &mut self.layout;
        match (key, v) {
            ("flex-direction", "row") => l.flex_direction = FlexDirection::Row,
            ("flex-direction", "column") => l.flex_direction = FlexDirection::Column,
            ("align-items", "center") => l.align_items = AlignItems::CENTER,
            ("justify-content", "center") => l.justify_content = JustifyContent::CENTER,
            ("justify-content", "space-between") => {
                l.justify_content = JustifyContent::SPACE_BETWEEN
            }
            ("flex-grow", _) => l.flex_grow = number(v)?,
            ("width", _) => l.size.width = length(number(v)?),
            ("height", _) => l.size.height = length(number(v)?),
            ("gap", _) => {
                let n = length(number(v)?);
                l.gap = Size {
                    width: n,
                    height: n,
                };
            }
            ("padding", _) => {
                let values = v
                    .split_whitespace()
                    .map(number)
                    .collect::<Result<Vec<_>, _>>()?;
                let (y, x) = match values.as_slice() {
                    [a] => (*a, *a),
                    [a, b] => (*a, *b),
                    _ => return Err("padding takes one or two lengths".into()),
                };
                l.padding = Rect {
                    top: length(y),
                    bottom: length(y),
                    left: length(x),
                    right: length(x),
                };
            }
            ("opacity", _) => self.opacity = scalar(v)?.clamp(0., 1.),
            ("transform", _) => self.transform = Transform::parse(v)?,
            ("background", _) => self.bg = Some(color(v)?),
            ("border-color", _) => self.border = Some(color(v)?),
            ("border-radius", _) => self.radius = number(v)?,
            ("font-size", _) => self.size = number(v)?,
            ("font-weight", _) => self.weight = number(v)?,
            ("font-family", "serif") => self.serif = true,
            ("color", _) => self.color = color(v)?,
            ("text-align", "center") => self.align = Align::Center,
            ("text-align", "right") => self.align = Align::Right,
            _ => return Err(format!("unsupported CSS: {key}: {v}")),
        }
        Ok(())
    }
}
