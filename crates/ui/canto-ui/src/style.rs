mod cascade;
mod containment;
use containment::Scope;
mod colors;
mod functions;
mod timing;
mod vector;
pub(crate) use vector::svg_path;
mod wide;
pub(crate) use colors::color;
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
    pub flow: crate::layout::Flow,
    pub vector: Option<Box<vector::Vector>>,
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
    pub inverse_perspective: f32,
    pub perspective_origin: crate::motion::Origin,
    pub preserve_depth: bool,
    pub hide_back: bool,
    projected_child: bool,
    pub order: i32,
    pub hidden: bool,
    pub passthrough: bool,
    pub cursor: Option<winit::window::CursorIcon>,
    pub accent: Option<Color>,
    pub contain: [bool; 2],
    scroll: scroll::Scroll,
    containment: containment::Containment,
    pub smooth: bool,
    scheme: Option<bool>,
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
            flow: Default::default(),
            vector: None,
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
            inverse_perspective: 0.,
            perspective_origin: Default::default(),
            preserve_depth: false,
            hide_back: false,
            projected_child: false,
            order: 0,
            hidden: false,
            passthrough: false,
            cursor: None,
            accent: None,
            contain: [false; 2],
            scroll: Default::default(),
            containment: Default::default(),
            smooth: false,
            scheme: None,
            size: 14.,
            weight: 450.,
            color: Color::white(),
            align: Align::Left,
            vars: Vars::new(),
            computed: HashMap::new(),
        }
    }
}
mod queries;
use queries::Query;
struct Rule {
    generated: Option<bool>,
    layer: usize,
    selector: Selector,
    props: Vec<Decl>,
    guards: Vec<(bool, Query)>,
}
#[derive(Default)]
pub(crate) struct Sheet {
    pub filters: crate::visual::Filters,
    pub warnings: Option<std::cell::RefCell<Vec<crate::stylesheet::CssWarning>>>,
    rules: Vec<Rule>,
    layers: HashMap<(usize, String), usize>,
    layer_paths: Vec<Vec<usize>>,
    has_generated: bool,
    frames: HashMap<String, Keyframes>,
    deferred: HashMap<String, Vec<Part>>,
    pub parent_dependent: bool,
    pub responsive: bool,
    pub live: bool,
    pub scan_tree: bool,
    pub scan_ancestors: bool,
    pub scan_siblings: bool,
    pub complex_states: bool,
    pub depth_order: bool,
}
impl Sheet {
    pub(crate) fn rule_count(&self) -> usize {
        self.rules.len()
    }
    pub fn note_dependencies(&mut self, css: &str) {
        self.depth_order |= css.contains("transform-style");
        self.parent_dependent |= css.contains("@container")
            || css.contains("cq")
            || css.contains('%') && crate::values::MATH.iter().any(|s| css.contains(s));
        self.responsive |= [
            "@media",
            "light-dark(",
            "vw",
            "vh",
            "dvi",
            "dvb",
            "svi",
            "svb",
            "lvi",
            "lvb",
            "vmin",
            "vmax",
        ]
        .iter()
        .any(|s| css.contains(s))
            || css.match_indices('v').any(|(i, _)| {
                i > 0
                    && css.as_bytes()[i - 1].is_ascii_digit()
                    && css
                        .as_bytes()
                        .get(i + 1)
                        .is_some_and(|c| matches!(c, b'i' | b'b'))
            });
    }
    pub fn parse(css: &str) -> Result<Self, String> {
        let mut s = Self::default();
        s.note_dependencies(css);
        let mut parts = css::tokens(css)?;
        if css.contains("@function") {
            parts = functions::expand(&parts)?
        }
        s.collect(&parts, &[], &[], usize::MAX)?;
        s.rank_layers();
        s.rules.sort_by_key(|rule| rule.selector.specificity);
        Ok(s)
    }
    pub fn matching(&self, node: impl css::Subject) -> Vec<usize> {
        self.rules
            .iter()
            .enumerate()
            .filter_map(|(i, r)| (r.generated.is_none() && r.selector.matches(node)).then_some(i))
            .collect()
    }
    pub fn generated(
        &self,
        node: roxmltree::Node<'_, '_>,
        before: bool,
    ) -> Result<Option<(Vec<usize>, String)>, String> {
        if !self.has_generated {
            return Ok(None);
        }
        let rules = self
            .rules
            .iter()
            .enumerate()
            .filter_map(|(i, r)| {
                (r.generated == Some(before) && r.selector.matches(node)).then_some(i)
            })
            .collect::<Vec<_>>();
        if rules.is_empty() {
            return Ok(None);
        }
        let Some((_, decl)) = self
            .applicable(&[], &rules, Context::default(), None, None)
            .into_iter()
            .rev()
            .find(|(_, d)| d.name == "content")
        else {
            return Ok(None);
        };
        let mut text = String::new();
        for part in &decl.value {
            match part.raw.as_str() {
                "none" | "normal" => return Ok(None),
                " " => (),
                "attr(" => {
                    let [key] = trim(&part.children) else {
                        return Err("attr needs one attribute".into());
                    };
                    text.push_str(node.attribute(key.raw.as_str()).unwrap_or(""))
                }
                _ => text.push_str(
                    cssparser::Parser::new(&part.raw)
                        .expect_string()
                        .map_err(|_| "expected a quoted string or attr() in content")?,
                ),
            }
        }
        Ok(Some((rules, text)))
    }
    #[cfg(test)]
    pub fn resolve(
        &self,
        rules: &[usize],
        parent: Option<&Style>,
        ctx: Context,
    ) -> Result<Style, String> {
        self.resolve_inline(rules, parent, ctx, &[])
    }
    pub fn resolve_inline(
        &self,
        rules: &[usize],
        parent: Option<&Style>,
        mut ctx: Context,
        inline: &[Decl],
    ) -> Result<Style, String> {
        let mut s = Style::default();
        if let Some(p) = parent {
            s.vars.clone_from(&p.vars);
            s.size = p.size;
            s.weight = p.weight;
            s.color = p.color;
            s.align = p.align;
            s.cursor = p.cursor;
            s.accent = p.accent;
            s.passthrough = p.passthrough;
            s.hidden = p.hidden;
            s.layout.direction = p.layout.direction;
            s.text = p.text.inherit();
            s.scheme = p.scheme;
            s.vector = p.vector.as_deref().map(vector::Vector::inherit);
            s.computed.extend(
                p.computed
                    .iter()
                    .filter(|(k, _)| wide::inherited(k))
                    .map(|(k, v)| (k.clone(), v.clone())),
            );
        }
        let ancestors = parent.and_then(|p| Scope::for_child(p, ctx.parent));
        if let Some(scope) = Scope::lookup(ancestors.as_deref(), None, 1) {
            let width = scope.size.0;
            let height = Scope::nearest(Some(scope), None, 2).map_or(ctx.viewport.1, |v| v.1);
            ctx.container = Some((width, height));
        }
        let mut props = self.applicable(inline, rules, ctx, ancestors.as_deref(), parent);
        // CSS all preserves custom properties and the writing direction.
        if let Some(i) = props
            .iter()
            .rposition(|(state, d)| *state == State::Base && d.name == "all")
        {
            let value = serialize(&props[i].1.value);
            match value.trim() {
                "initial" => {
                    let direction = s.layout.direction;
                    let vars = std::mem::take(&mut s.vars);
                    s = Style::default();
                    s.vars = vars;
                    s.layout.direction = direction;
                }
                "unset" | "revert" => (),
                _ => return Err("all supports initial, unset or revert".into()),
            }
            s.computed.insert("all".into(), value);
            let mut index = 0;
            props.retain(|(state, d)| {
                let keep = *state != State::Base
                    || d.name.starts_with("--")
                    || d.name == "direction"
                    || index > i;
                index += 1;
                keep
            });
        }
        s.projected_child = parent.is_some_and(|p| p.preserve_depth || p.inverse_perspective > 0.);
        s.containment.ancestors = ancestors;
        let mut local_vars = false;
        for (state, d) in &props {
            if d.name.starts_with("--") {
                local_vars = true;
                if *state != State::Base {
                    return Err("state variables unsupported".into());
                }
                match d.value.as_slice() {
                    [val] if val.raw == "initial" => {
                        s.vars.remove(&d.name);
                    }
                    [val] if matches!(val.raw.as_str(), "inherit" | "unset" | "revert") => {
                        if let Some(value) = parent.and_then(|p| p.vars.get(&d.name)) {
                            s.vars.insert(d.name.clone(), value.clone());
                        } else {
                            s.vars.remove(&d.name);
                        }
                    }
                    _ => {
                        s.vars.insert(d.name.clone(), d.value.clone());
                    }
                }
            }
        }
        if local_vars {
            crate::values::compute_variables(&mut s.vars)?;
        }
        if let Some((_, d)) = props
            .iter()
            .rev()
            .find(|(state, d)| *state == State::Base && d.name == "color-scheme")
        {
            let value = ctx.value(&d.value, &s.vars, "color-scheme")?;
            s.scheme = match value.trim() {
                "light" | "only light" => Some(false),
                "dark" | "only dark" => Some(true),
                "light dark" | "dark light" | "normal" => None,
                _ => return Err("invalid color scheme".into()),
            };
            s.computed.insert(d.name.clone(), value);
        }
        ctx.dark = s.scheme.unwrap_or(ctx.dark);
        // Relative lengths use the computed font size, independent of source order.
        ctx.font = s.size;
        if let Some((_, d)) = props.iter().rev().find(|(_, d)| d.name == "font-size") {
            let v = wide::resolve(
                ctx.value(&d.value, &s.vars, "font-size")?,
                "font-size",
                parent,
            )?;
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
            let value = wide::resolve(
                ctx.value(&d.value, &s.vars, "direction")?,
                "direction",
                parent,
            )?;
            s.set("direction", &value)?;
            s.computed.insert("direction".into(), value);
        }
        ctx.color = s.color;
        if let Some((_, d)) = props
            .iter()
            .rev()
            .find(|(state, d)| *state == State::Base && d.name == "color")
        {
            let value = wide::resolve(ctx.value(&d.value, &s.vars, "color")?, "color", parent)?;
            s.color = color(&value)?;
            ctx.color = s.color;
            s.computed.insert(d.name.clone(), value);
        }
        let mut frames = std::borrow::Cow::Borrowed(&self.frames);
        if !self.deferred.is_empty() {
            for (_, decl) in props
                .iter()
                .filter(|(_, d)| matches!(d.name.as_str(), "animation" | "animation-name"))
            {
                let value = ctx.value(&decl.value, &s.vars, &decl.name)?;
                for item in crate::motion::list(&value)?.into_iter().flatten() {
                    if let Some(body) = self.deferred.get(item) {
                        frames.to_mut().insert(
                            item.to_owned(),
                            Keyframes::from_context(body, ctx, &s.vars)?,
                        );
                    }
                }
            }
        }
        for (state, d) in props {
            let k = d.name.as_str();
            if k == "content"
                || k.starts_with("--")
                || (state == State::Base
                    && matches!(k, "font-size" | "direction" | "color-scheme" | "color"))
            {
                continue;
            }
            let value = wide::resolve(ctx.value(&d.value, &s.vars, k)?, k, parent)?;
            let v = value.trim();
            match state {
                State::Hover => s.hover.set(k, v)?,
                State::Active => s.active.set(k, v)?,
                State::Checked => s.checked.set(k, v)?,
                State::Focus => s.focus.set(k, v)?,
                State::Base => {
                    if k == "offset" {
                        s.computed.retain(|key, _| !key.starts_with("offset-"));
                    }
                    if k == "animation-range" {
                        s.computed.remove("animation-range-start");
                        s.computed.remove("animation-range-end");
                    }
                    if k == "animation" || k == "transition" {
                        let prefix = if k == "animation" {
                            "animation-"
                        } else {
                            "transition-"
                        };
                        s.computed.retain(|key, _| !key.starts_with(prefix));
                    }
                    if k == "animation" {
                        s.animation = Animations::parse(v, &frames)?
                    } else if k == "filter" {
                        // Resolve SVG colors after the cascade, regardless of source order.
                    } else if !k.starts_with("animation-")
                        && !k.starts_with("transition-")
                        && !matches!(k, "translate" | "rotate" | "scale")
                        && let Err(message) = s.set(k, v)
                    {
                        if let Some(warnings) = &self.warnings
                            && message.starts_with("unsupported CSS:")
                        {
                            let (line, column) = d.location;
                            let mut warnings = warnings.borrow_mut();
                            if !warnings.iter().any(|w| {
                                (w.line, w.column, w.property.as_str()) == (line, column, k)
                            }) {
                                warnings.push(crate::stylesheet::CssWarning {
                                    line,
                                    column,
                                    property: k.to_owned(),
                                    message,
                                });
                            }
                            continue;
                        }
                        return Err(message);
                    }
                    wide::remember_edges(&mut s, k, v);
                    s.computed.insert(k.into(), v.into());
                }
            }
        }
        if s.computed.keys().any(|k| {
            k.starts_with("animation-")
                || k.starts_with("transition-")
                || matches!(k.as_str(), "translate" | "rotate" | "scale")
        }) {
            s.finish_motion(&frames)?;
        }
        if let Some(v) = s.computed.get("offset-anchor").filter(|v| *v != "auto") {
            s.path.anchor = Some(crate::motion::Origin::parse(v)?);
        }
        if let Some(v) = s.computed.get("offset-position") {
            s.path.set_position(v)?;
        }
        if let Some(v) = s.computed.get("filter") {
            let linear = s
                .computed
                .get("color-interpolation-filters")
                .is_none_or(|v| v != "sRGB");
            s.decoration.set_filter(v, &self.filters, linear)?;
        }
        if let Some(value) = s.computed.get("text-align")
            && matches!(value.as_str(), "start" | "end")
        {
            s.align = if s.layout.direction.is_rtl() == (value == "start") {
                Align::Right
            } else {
                Align::Left
            };
        }
        s.decoration.validate_masks()?;
        s.finish_containment()?;
        s.flow.table.finish(&mut s.layout);
        if let Some(v) = s.computed.get("offset-rotate") {
            s.path.set_rotate(v)?;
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
        self.base.transform.has_projection()
            || self.layout_transition.seconds > 0.
            || [
                "animation",
                "animation-name",
                "offset-path",
                "offset",
                "transition",
                "transition-duration",
            ]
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
        if !projected
            && !self.projected_child
            && (self.base.transform.has_projection() || self.animation.has_projection())
        {
            return Err("3D transforms need a ProjectedScene root or a parent with perspective or preserve-3d".into());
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
        if key == "contain" || key.starts_with("contain-intrinsic-") || key.starts_with("container")
        {
            return self.set_containment(key, v);
        }
        if (key.starts_with("corner") || key.ends_with("-radius"))
            && self
                .decoration
                .corner(key, v, self.layout.direction.is_rtl())?
        {
            return Ok(());
        }
        if key.starts_with("border-")
            && self
                .decoration
                .logical_border(key, v, self.layout.direction.is_rtl())?
        {
            return Ok(());
        }
        if key.starts_with("scroll-") && self.set_scroll(key, v)? {
            return Ok(());
        }
        if crate::layout::apply(&mut self.layout, &mut self.flow, key, v)? {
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
            ("word-wrap", _) => {
                self.text.set("overflow-wrap", v)?;
            }
            ("text-wrap" | "text-wrap-mode", "wrap" | "nowrap") => {
                self.text
                    .set("white-space", if v == "wrap" { "normal" } else { "nowrap" })?;
            }
            ("transition", _) => self.transitions = Transitions::parse(v)?,
            ("order", _) => self.order = v.parse().map_err(|_| "expected integer order")?,
            ("visibility", "visible") => self.hidden = false,
            ("visibility", "hidden") => self.hidden = true,
            ("cursor", "auto") => self.cursor = None,
            ("cursor", _) => {
                self.cursor = Some(v.parse().map_err(|_| format!("unsupported cursor {v}"))?)
            }
            ("pointer-events", "none") => self.passthrough = true,
            ("pointer-events", "auto") => self.passthrough = false,
            ("accent-color", "auto") => self.accent = None,
            ("accent-color", _) => self.accent = Some(color(v)?),
            ("overscroll-behavior", _) => {
                let args = v
                    .split_whitespace()
                    .map(overscroll)
                    .collect::<Result<Vec<_>, _>>()?;
                self.contain = match args.as_slice() {
                    [v] => [*v, *v],
                    [x, y] => [*x, *y],
                    _ => return Err("expected one or two overscroll values".into()),
                }
            }
            ("overscroll-behavior-x" | "overscroll-behavior-inline", _) => {
                self.contain[0] = overscroll(v)?
            }
            ("overscroll-behavior-y" | "overscroll-behavior-block", _) => {
                self.contain[1] = overscroll(v)?
            }
            ("z-index", "auto") => self.z = 0,
            ("z-index", _) => self.z = v.parse().map_err(|_| "invalid z-index")?,
            ("offset-position" | "offset-rotate" | "offset-anchor", _) => (),
            ("offset", _) => {
                (self.path, self.base.distance) = crate::motion::MotionPath::offset(v)?
            }
            ("offset-path", _) => self.path = crate::motion::MotionPath::parse(v)?,
            ("view-transition-name" | "view-transition-class", _) => {
                let names = v.split_whitespace().collect::<Vec<_>>();
                if names.is_empty()
                    || (names.len() > 1
                        && (key == "view-transition-name" || names.contains(&"none")))
                    || names.iter().any(|n| {
                        n.starts_with(|c: char| c.is_ascii_digit())
                            || !n
                                .chars()
                                .all(|c| c.is_alphanumeric() || c == '_' || c == '-')
                    })
                {
                    return Err(format!("invalid {key} {v}"));
                }
            }
            ("color-interpolation-filters", "sRGB" | "linearRGB" | "auto") => (),
            ("perspective", "none") => self.inverse_perspective = 0.,
            ("perspective", _) => self.inverse_perspective = 1. / number(v)?.max(1.),
            ("perspective-origin", _) => self.perspective_origin = crate::motion::Origin::parse(v)?,
            ("transform-style", "preserve-3d" | "flat") => self.preserve_depth = v == "preserve-3d",
            ("backface-visibility", "hidden" | "visible") => self.hide_back = v == "hidden",
            ("transform-origin", _) => self.base.origin = crate::motion::Origin::parse(v)?,
            ("layout-transition", _) => {
                self.layout_transition = crate::motion::Timing::transition(v)?
            }
            ("font", _) => {
                let mut words = v.split_whitespace();
                let mut family = false;
                for word in words.by_ref() {
                    let (size, height) = word
                        .split_once('/')
                        .map_or((word, None), |(n, h)| (n, Some(h)));
                    if size.ends_with("px") {
                        self.size = number(size)?;
                        if let Some(h) = height {
                            self.text.set("line-height", h)?;
                        }
                        family = true;
                        break;
                    }
                    if word == "italic" {
                        self.text.set("font-style", word)?;
                    } else {
                        self.set("font-weight", word)?;
                    }
                }
                if !family {
                    return Err("font needs a px size".into());
                }
                let names = words.collect::<Vec<_>>().join(" ");
                self.text.set("font-family", &names)?;
            }
            ("font-weight", "bold") => self.weight = 700.,
            ("font-weight", "normal") => self.weight = 400.,
            ("font-weight", _) => self.weight = number(v)?,
            ("color", _) => self.color = color(v)?,
            ("text-align", "start" | "end") => (), // Resolve after direction and inheritance.
            ("text-align", "center") => self.align = Align::Center,
            ("text-align", "right") => self.align = Align::Right,
            ("text-align", "left") => self.align = Align::Left,
            _ if self.text.set(key, v)?
                || self.decoration.set(key, v)?
                || self.set_vector(key, v)? => {}
            _ => return Err(format!("unsupported CSS: {key}: {v}")),
        }
        Ok(())
    }
}

fn overscroll(v: &str) -> Result<bool, String> {
    match v {
        "auto" => Ok(false),
        "contain" | "none" => Ok(true),
        _ => Err(format!("invalid overscroll mode {v}")),
    }
}
