use crate::keyframes::{Animation, Keyframes, block, declarations};
use crate::motion::{Patch, Transform, Transitions, Visual, scalar};
use crate::paint::{Align, Color};
use std::collections::HashMap;
use taffy::prelude::*;

pub(crate) struct Style {
    pub layout: taffy::Style,
    pub base: Visual,
    pub animation: Option<Animation>,
    pub hover: Patch,
    pub checked: Patch,
    pub active: Patch,
    pub transitions: Transitions,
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
            base: Visual::default(),
            animation: None,
            hover: Patch::default(),
            checked: Patch::default(),
            active: Patch::default(),
            transitions: Transitions::default(),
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
pub(crate) struct Sheet<'a> {
    rules: Vec<Rule<'a>>,
    frames: HashMap<&'a str, Keyframes>,
}
impl<'a> Sheet<'a> {
    pub fn parse(mut css: &'a str) -> Result<Self, String> {
        let mut rules = vec![];
        let mut frames = HashMap::new();
        while !css.trim().is_empty() {
            css = css.trim_start();
            if let Some(comment) = css.strip_prefix("/*") {
                css = comment.split_once("*/").ok_or("unclosed comment")?.1;
                continue;
            }
            let (selector, body, rest) = block(css)?;
            css = rest;
            if let Some(name) = selector.strip_prefix("@keyframes ") {
                let name = name.trim();
                if name.split_whitespace().count() != 1 {
                    return Err("expected animation name".into());
                }
                frames.insert(name, Keyframes::parse(body)?);
                continue;
            }
            let base = selector.split_once(':').map_or(selector, |(s, _)| s);
            if selector.contains(':')
                && !selector.ends_with(":active")
                && !selector.ends_with(":hover")
                && !selector.ends_with(":checked")
            {
                return Err(format!("unsupported selector {selector}"));
            }
            if base.is_empty() || base.contains([' ', ',', ':', '{']) {
                return Err(format!("invalid selector {selector}"));
            }
            let props = declarations(body)?;
            rules.push((selector, props));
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
        let sheet = Self { rules, frames };
        for (selector, props) in &sheet.rules {
            let state = selector.split_once(':').map_or("", |(_, state)| state);
            sheet.apply(&mut Style::default(), state, props)?;
        }
        Ok(sheet)
    }

    fn apply(&self, style: &mut Style, state: &str, props: &[(&str, &str)]) -> Result<(), String> {
        for &(k, v) in props {
            match state {
                "hover" => style.hover.set(k, v)?,
                "active" => style.active.set(k, v)?,
                "checked" => style.checked.set(k, v)?,
                _ if k == "animation" => {
                    style.animation = if v == "none" {
                        None
                    } else {
                        let name = v
                            .split_whitespace()
                            .next()
                            .ok_or("missing animation name")?;
                        let frames = self
                            .frames
                            .get(name)
                            .ok_or_else(|| format!("unknown keyframes {name}"))?;
                        Some(Animation::parse(v, frames.clone())?)
                    };
                }
                _ => style.set(k, v)?,
            }
        }
        Ok(())
    }
    pub fn resolve(&self, tag: &str, id: &str, classes: &str) -> Result<Style, String> {
        let mut style = Style::default();
        for (selector, props) in &self.rules {
            let (selector, state) = selector.split_once(':').unwrap_or((selector, ""));
            if selector == tag
                || selector.strip_prefix('#') == Some(id)
                || classes
                    .split_whitespace()
                    .any(|class| selector.strip_prefix('.') == Some(class))
            {
                self.apply(&mut style, state, props)?;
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
impl Patch {
    pub fn set(&mut self, key: &str, v: &str) -> Result<(), String> {
        match key {
            "opacity" => self.opacity = Some(scalar(v)?.clamp(0., 1.)),
            "transform" => self.transform = Some(Transform::parse(v)?),
            "background" => self.bg = Some(color(v)?),
            _ => return Err(format!("unsupported animated property {key}")),
        }
        Ok(())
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
            ("background" | "transform" | "opacity", _) => {
                let mut patch = Patch::default();
                patch.set(key, v)?;
                patch.apply(&mut self.base);
            }
            ("transition", _) => self.transitions = Transitions::parse(v)?,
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
