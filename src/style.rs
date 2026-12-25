mod scroll;
use crate::{
    css::{self, Decl, Part, Selector, State, serialize, trim},
    keyframes::{Animations, Keyframes},
    motion::{Patch, Transform, Transitions, Visual, scalar},
    paint::{Align, Color},
    values::{Context, Vars},
    visual::Decoration,
};
use std::collections::HashMap;

pub(crate) struct Style {
    pub layout: taffy::Style,
    pub base: Visual,
    pub animation: Animations,
    pub hover: Patch,
    pub checked: Patch,
    pub active: Patch,
    pub focus: Patch,
    pub transitions: Transitions,
    pub decoration: Decoration,
    pub text: crate::typography::TextStyle,
    pub path: crate::motion::MotionPath,
    pub layout_transition: crate::motion::Timing,
    pub z: i32,
    scroll: scroll::Scroll,
    pub smooth: bool,
    pub size: f32,
    pub weight: f32,
    pub color: Color,
    pub align: Align,
    vars: Vars,
    pub computed: HashMap<String, String>,
}
impl Default for Style {
    fn default() -> Self {
        Self {
            layout: crate::layout::defaults(),
            base: Visual::default(),
            animation: Animations::default(),
            hover: Patch::default(),
            checked: Patch::default(),
            active: Patch::default(),
            focus: Patch::default(),
            transitions: Transitions::default(),
            decoration: Decoration::default(),
            text: Default::default(),
            path: Default::default(),
            layout_transition: Default::default(),
            z: 0,
            scroll: Default::default(),
            smooth: false,
            size: 14.,
            weight: 450.,
            color: Color::white(),
            align: Align::Left,
            vars: Vars::new(),
            computed: HashMap::new(),
        }
    }
}
#[derive(Clone)]
enum Query {
    Min(bool, f32),
    Max(bool, f32),
    Dark(bool),
}
impl Query {
    fn parse(head: &[Part]) -> Result<Self, String> {
        let [q] = trim(head) else {
            return Err("expected a parenthesized query".into());
        };
        if q.raw != "(" {
            return Err("expected query".into());
        }
        let v = serialize(&q.children);
        let (key, value) = v.split_once(':').ok_or("missing query value")?;
        let value = value.trim();
        if key.trim() == "prefers-color-scheme" {
            return match value {
                "light" => Ok(Self::Dark(false)),
                "dark" => Ok(Self::Dark(true)),
                _ => Err("invalid color scheme".into()),
            };
        }
        let size = number(value)?;
        match key.trim() {
            "min-width" => Ok(Self::Min(false, size)),
            "min-height" => Ok(Self::Min(true, size)),
            "max-width" => Ok(Self::Max(false, size)),
            "max-height" => Ok(Self::Max(true, size)),
            _ => Err(format!("unsupported query {key}")),
        }
    }
    fn matches(&self, size: (f32, f32), dark: bool) -> bool {
        match *self {
            Self::Dark(d) => d == dark,
            Self::Min(y, n) => (if y { size.1 } else { size.0 }) >= n,
            Self::Max(y, n) => (if y { size.1 } else { size.0 }) <= n,
        }
    }
}
struct Rule {
    selector: Selector,
    props: Vec<Decl>,
    guards: Vec<(bool, Query)>,
}
#[derive(Default)]
pub(crate) struct Sheet {
    rules: Vec<Rule>,
    frames: HashMap<String, Keyframes>,
    pub parent_dependent: bool,
    pub responsive: bool,
}
impl Sheet {
    pub(crate) fn rule_count(&self) -> usize {
        self.rules.len()
    }
    pub fn parse(css: &str) -> Result<Self, String> {
        let mut s = Self {
            parent_dependent: css.contains("@container")
                || css.contains('%')
                    && ["calc(", "min(", "max(", "clamp("]
                        .iter()
                        .any(|s| css.contains(s)),
            responsive: ["@media", "vw", "vh", "vmin", "vmax"]
                .iter()
                .any(|s| css.contains(s)),
            ..Default::default()
        };
        s.collect(&css::tokens(css)?, &[])?;
        s.rules.sort_by_key(|rule| rule.selector.specificity);
        Ok(s)
    }
    fn collect(&mut self, mut parts: &[Part], guards: &[(bool, Query)]) -> Result<(), String> {
        while !trim(parts).is_empty() {
            let i = parts
                .iter()
                .position(|p| p.raw == "{")
                .ok_or("expected CSS rule block")?;
            let head = trim(&parts[..i]);
            let body = &parts[i].children;
            parts = &parts[i + 1..];
            let name = &head.first().ok_or("missing selector")?.raw;
            match name.as_str() {
                "@keyframes" => {
                    let [key] = trim(&head[1..]) else {
                        return Err("expected animation name".into());
                    };
                    self.frames
                        .insert(key.raw.clone(), Keyframes::from_parts(body)?);
                }
                "@media" | "@container" => {
                    let mut nested = guards.to_vec();
                    for q in head[1..].split(|p| p.raw == "and") {
                        nested.push((name == "@container", Query::parse(q)?))
                    }
                    self.collect(body, &nested)?;
                }
                _ if name.starts_with('@') => return Err(format!("unknown at-rule {name}")),
                _ => {
                    let props = css::declarations(body)?;
                    for selector in head.split(|p| p.raw == ",") {
                        self.rules.push(Rule {
                            selector: Selector::parse(selector)?,
                            props: props.clone(),
                            guards: guards.to_vec(),
                        });
                    }
                }
            }
        }
        Ok(())
    }
    pub fn matching(&self, node: roxmltree::Node<'_, '_>) -> Vec<usize> {
        self.rules
            .iter()
            .enumerate()
            .filter_map(|(i, r)| r.selector.matches(node).then_some(i))
            .collect()
    }
    pub fn resolve(
        &self,
        rules: &[usize],
        parent: Option<&Style>,
        mut ctx: Context,
    ) -> Result<Style, String> {
        let mut s = Style::default();
        if let Some(p) = parent {
            s.vars.clone_from(&p.vars);
            s.size = p.size;
            s.weight = p.weight;
            s.color = p.color;
            s.align = p.align;
            s.layout.direction = p.layout.direction;
            s.text = p.text.inherit();
        }
        let mut props = vec![];
        for &index in rules {
            let rule = &self.rules[index];
            if !rule.guards.iter().all(|(container, q)| {
                q.matches(if *container { ctx.parent } else { ctx.viewport }, ctx.dark)
            }) {
                continue;
            }
            for decl in &rule.props {
                props.push((rule.selector.state, decl));
            }
        }
        props.sort_by_key(|(_, d)| d.important);
        for (state, d) in &props {
            if d.name.starts_with("--") {
                if *state != State::Base {
                    return Err("state variables unsupported".into());
                }
                s.vars.insert(d.name.clone(), d.value.clone());
            }
        }
        // Relative lengths use the computed font size, independent of source order.
        ctx.font = s.size;
        if let Some((_, d)) = props.iter().rev().find(|(_, d)| d.name == "font-size") {
            let v = ctx.value(&d.value, &s.vars, "font-size")?;
            s.size = if let Some(n) = v.strip_suffix('%') {
                ctx.font * number(n)? / 100.
            } else {
                number(&v)?
            };
            ctx.font = s.size;
            s.computed.insert(d.name.clone(), format!("{}px", s.size));
        }
        if parent.is_none() {
            ctx.root = s.size
        }
        if let Some((_, d)) = props
            .iter()
            .rev()
            .find(|(state, d)| *state == State::Base && d.name == "direction")
        {
            let value = ctx.value(&d.value, &s.vars, "direction")?;
            s.set("direction", &value)?;
            s.computed.insert("direction".into(), value);
        }
        for (state, d) in props {
            let k = d.name.as_str();
            if k.starts_with("--")
                || (state == State::Base && matches!(k, "font-size" | "direction"))
            {
                continue;
            }
            let value = ctx.value(&d.value, &s.vars, k)?;
            let v = value.trim();
            match state {
                State::Hover => s.hover.set(k, v)?,
                State::Active => s.active.set(k, v)?,
                State::Checked => s.checked.set(k, v)?,
                State::Focus => s.focus.set(k, v)?,
                State::Base => {
                    if k == "animation" {
                        s.animation = Animations::parse(v, &self.frames)?
                    } else if k.starts_with("animation-") {
                        s.animation.set(k, v)?
                    } else {
                        s.set(k, v)?
                    }
                    s.computed.insert(k.into(), v.into());
                }
            }
        }
        let [top, right, bottom, left] = s.decoration.border_widths().map(taffy::prelude::length);
        s.layout.border = taffy::Rect {
            top,
            right,
            bottom,
            left,
        };
        Ok(s)
    }
}

fn number(s: &str) -> Result<f32, String> {
    s.strip_suffix("px")
        .unwrap_or(s)
        .parse::<f32>()
        .ok()
        .filter(|x| x.is_finite() && *x >= 0.)
        .ok_or_else(|| format!("invalid length {s}"))
}
pub(crate) fn color(s: &str) -> Result<Color, String> {
    let c = color::parse_color(s)
        .map_err(|_| format!("invalid color {s}"))?
        .to_alpha_color::<color::Srgb>()
        .to_rgba8();
    Ok(Color::rgba(c.r, c.g, c.b, c.a))
}
impl Patch {
    pub fn set(&mut self, key: &str, v: &str) -> Result<(), String> {
        match key {
            "opacity" => self.opacity = Some(scalar(v)?.clamp(0., 1.)),
            "offset-distance" => self.distance = Some(crate::motion::distance(v)?),
            "transform" => self.transform = Some(Transform::parse(v)?),
            "background" | "background-color" => self.bg = Some(color(v)?),
            _ => return Err(format!("unsupported animated property {key}")),
        }
        Ok(())
    }
}
impl Style {
    /// A static node can skip motion sampling until its style is recomputed.
    pub fn is_dynamic(&self) -> bool {
        self.layout_transition.seconds > 0.
            || ["animation", "offset-path", "transition"]
                .iter()
                .any(|name| {
                    self.computed
                        .get(*name)
                        .is_some_and(|value| value != "none")
                })
            || [self.hover, self.active, self.checked, self.focus]
                .iter()
                .any(|patch| {
                    patch.bg.is_some()
                        || patch.opacity.is_some()
                        || patch.transform.is_some()
                        || patch.distance.is_some()
                })
    }
    pub fn validate_projection(&self, projected: bool) -> Result<(), String> {
        if !projected && (self.base.transform.has_projection() || self.animation.has_projection()) {
            return Err("3D transforms require a ProjectedScene root".into());
        }
        if [self.hover, self.checked, self.focus, self.active]
            .iter()
            .any(|p| p.transform.is_some_and(Transform::has_projection))
        {
            return Err("3D state transforms unsupported".into());
        }
        Ok(())
    }

    fn set(&mut self, key: &str, v: &str) -> Result<(), String> {
        if key.starts_with("scroll-") && self.set_scroll(key, v)? {
            return Ok(());
        }
        if crate::layout::set(&mut self.layout, key, v)? {
            return Ok(());
        }
        match (key, v) {
            ("background", _) if color(v).is_ok() => {
                self.decoration.set("background-image", "none")?;
                self.base.bg = color(v)?;
            }
            ("offset-distance" | "background-color" | "transform" | "opacity", _) => {
                let mut patch = Patch::default();
                patch.set(key, v)?;
                patch.apply(&mut self.base);
            }
            ("transition", _) => self.transitions = Transitions::parse(v)?,
            ("z-index", "auto") => self.z = 0,
            ("z-index", _) => self.z = v.parse().map_err(|_| "invalid z-index")?,
            ("offset-path", _) => self.path = crate::motion::MotionPath::parse(v)?,
            ("transform-origin", _) => self.base.origin = crate::motion::Origin::parse(v)?,
            ("layout-transition", _) => {
                self.layout_transition = crate::motion::Timing::transition(v)?
            }
            ("font-weight", "bold") => self.weight = 700.,
            ("font-weight", "normal") => self.weight = 400.,
            ("font-weight", _) => self.weight = number(v)?,
            ("color", _) => self.color = color(v)?,
            ("text-align", "center") => self.align = Align::Center,
            ("text-align", "right") => self.align = Align::Right,
            ("text-align", "left") => self.align = Align::Left,
            _ if self.text.set(key, v)? || self.decoration.set(key, v)? => (),
            _ => return Err(format!("unsupported CSS: {key}: {v}")),
        }
        Ok(())
    }
}
