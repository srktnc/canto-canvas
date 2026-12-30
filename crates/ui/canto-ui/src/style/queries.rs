//! Shared media and container predicates. Compile comparisons once per sheet.
use super::{Part, Style, css, number, serialize, trim};

#[derive(Clone)]
pub(super) enum Query {
    Custom(String, Option<String>),
    Named(String, Box<Self>),
    All(Vec<Self>),
    Any(Vec<Self>),
    Not(Box<Self>),
    Constant(bool),
    Dark(bool),
    Portrait(bool),
    Size(Feature, Comparison, f32),
}
#[derive(Clone, Copy)]
pub(super) enum Feature {
    Width,
    Height,
    Ratio,
}
impl Feature {
    fn parse(k: &str) -> Option<Self> {
        match k {
            "width" | "inline-size" => Some(Self::Width),
            "height" | "block-size" => Some(Self::Height),
            "aspect-ratio" => Some(Self::Ratio),
            _ => None,
        }
    }
    fn threshold(self, v: &str) -> Result<f32, String> {
        if matches!(self, Self::Ratio)
            && let Some((x, y)) = v.split_once('/')
        {
            let d = number(y.trim())?;
            if d <= 0. {
                return Err("ratio denominator must be positive".into());
            }
            return Ok(number(x.trim())? / d);
        }
        if let Some(n) = v.strip_suffix("rem").or_else(|| v.strip_suffix("em")) {
            return Ok(number(n)? * 14.);
        }
        number(v)
    }
}
#[derive(Clone, Copy, PartialEq)]
pub(super) enum Comparison {
    Lt,
    Le,
    Eq,
    Ge,
    Gt,
}
impl Comparison {
    fn reversed(self) -> Self {
        match self {
            Self::Lt => Self::Gt,
            Self::Le => Self::Ge,
            Self::Ge => Self::Le,
            Self::Gt => Self::Lt,
            Self::Eq => Self::Eq,
        }
    }
    fn check(self, x: f32, y: f32) -> bool {
        match self {
            Self::Lt => x < y,
            Self::Le => x <= y,
            Self::Eq => x == y,
            Self::Ge => x >= y,
            Self::Gt => x > y,
        }
    }
}
impl Query {
    pub(super) fn container(parts: &[Part]) -> Result<Self, String> {
        let parts = trim(parts);
        // An unnamed style query uses the direct parent, even without size containment.
        if let [p] = parts
            && p.raw == "style("
        {
            let args = trim(&p.children);
            let mut args = args.splitn(2, |p| p.raw == ":");
            let [name] = trim(args.next().unwrap_or_default()) else {
                return Err("invalid style query name".into());
            };
            if !name.raw.starts_with("--") || name.raw.len() == 2 {
                return Err("style queries require a custom property".into());
            }
            let expected = args.next().map(|v| serialize(trim(v)));
            if expected.as_deref() == Some("") {
                return Err("empty style query value".into());
            }
            return Ok(Self::Custom(name.raw.clone(), expected));
        }
        if let [first, rest @ ..] = parts
            && !matches!(first.raw.as_str(), "(" | "not")
        {
            Ok(Self::Named(
                first.raw.clone(),
                Box::new(
                    if let [q] = trim(rest)
                        && q.raw == "style("
                    {
                        Self::container(rest)?
                    } else {
                        Self::parse(rest, false)?
                    },
                ),
            ))
        } else {
            Self::parse(parts, false)
        }
    }
    fn axes(&self) -> u8 {
        match self {
            Self::All(list) | Self::Any(list) => list.iter().map(Self::axes).max().unwrap_or(1),
            Self::Named(_, q) | Self::Not(q) => q.axes(),
            Self::Portrait(_) | Self::Size(Feature::Height | Feature::Ratio, _, _) => 2,
            _ => 1,
        }
    }
    pub(super) fn in_container(
        &self,
        scopes: Option<&super::Scope>,
        ctx: super::Context,
        parent: Option<&Style>,
    ) -> bool {
        let (test, name) = match self {
            Self::Named(n, q) => (q.as_ref(), Some(n.as_str())),
            _ => (self, None),
        };
        if let Self::Custom(key, expected) = test {
            let vars = if name.is_some() {
                super::Scope::lookup(scopes, name, 0).map(|p| &p.vars)
            } else {
                parent.map(|p| &p.vars)
            };
            return vars.and_then(|vars| vars.get(key)).is_some_and(|v| {
                expected
                    .as_ref()
                    .is_none_or(|value| serialize(trim(v)) == *value)
            });
        }

        // Existing sheets use the direct parent as an implicit query container.
        let size = if name.is_none() && super::Scope::lookup(scopes, None, 1).is_none() {
            Some(ctx.parent)
        } else {
            super::Scope::nearest(scopes, name, self.axes())
        };
        size.is_some_and(|size| self.matches(size, ctx.dark))
    }

    pub(super) fn parse(parts: &[Part], supports: bool) -> Result<Self, String> {
        let parts = trim(parts);
        let Some(first) = parts.first() else {
            return Err("expected query".into());
        };
        for op in [",", "or", "and"] {
            if parts.iter().any(|p| p.raw == op) {
                let items = parts
                    .split(|p| p.raw == op)
                    .map(|p| Self::parse(p, supports))
                    .collect::<Result<_, _>>()?;
                return Ok(if op == "and" {
                    Self::All(items)
                } else {
                    Self::Any(items)
                });
            }
        }
        if first.raw == "not" {
            return Ok(Self::Not(Box::new(Self::parse(&parts[1..], supports)?)));
        }
        if first.raw == "only" {
            return Self::parse(&parts[1..], supports);
        }
        let [part] = parts else {
            return Err("missing query operator".into());
        };
        match part.raw.as_str() {
            "screen" | "all" => return Ok(Self::Constant(true)),
            "print" => return Ok(Self::Constant(false)),
            "selector(" if supports => {
                return Ok(Self::Constant(css::Selector::parse(&part.children).is_ok()));
            }
            "(" if part
                .children
                .iter()
                .any(|p| matches!(p.raw.as_str(), "(" | "selector(")) =>
            {
                return Self::parse(&part.children, supports);
            }
            "(" => (),
            _ => return Err("expected a parenthesized condition".into()),
        }
        let value = serialize(&part.children);
        if supports {
            let (key, val) = value
                .split_once(':')
                .ok_or("missing declaration in @supports")?;
            return Ok(Self::Constant(
                Style::default().set(key.trim(), val.trim()).is_ok(),
            ));
        }
        if let Some((k, v)) = value.split_once(':') {
            let (k, v) = (k.trim(), v.trim());
            match k {
                "orientation" => {
                    return match v {
                        "portrait" => Ok(Self::Portrait(true)),
                        "landscape" => Ok(Self::Portrait(false)),
                        _ => Err("invalid orientation".into()),
                    };
                }
                "prefers-color-scheme" => {
                    return match v {
                        "light" => Ok(Self::Dark(false)),
                        "dark" => Ok(Self::Dark(true)),
                        _ => Err("invalid scheme".into()),
                    };
                }
                _ => (),
            }
            let (name, op) = if let Some(n) = k.strip_prefix("min-") {
                (n, Comparison::Ge)
            } else if let Some(n) = k.strip_prefix("max-") {
                (n, Comparison::Le)
            } else {
                (k, Comparison::Eq)
            };
            let f =
                Feature::parse(name).ok_or_else(|| format!("unsupported query feature {name}"))?;
            return Ok(Self::Size(f, op, f.threshold(v)?));
        }
        Self::range(&value)
    }
    fn range(mut s: &str) -> Result<Self, String> {
        let mut clauses = vec![];
        while let Some(i) = s.find(['<', '>', '=']) {
            let left = s[..i].trim();
            s = &s[i..];
            let (op, n) = if s.starts_with("<=") {
                (Comparison::Le, 2)
            } else if s.starts_with(">=") {
                (Comparison::Ge, 2)
            } else {
                (
                    match s.as_bytes()[0] {
                        b'<' => Comparison::Lt,
                        b'>' => Comparison::Gt,
                        _ => Comparison::Eq,
                    },
                    1,
                )
            };
            s = &s[n..];
            let right = s.split(['<', '>', '=']).next().unwrap().trim();
            let (feature, threshold, op) = if let Some(f) = Feature::parse(left) {
                (f, right, op)
            } else {
                (
                    Feature::parse(right).ok_or("expected a dimension in range query")?,
                    left,
                    op.reversed(),
                )
            };
            clauses.push(Self::Size(feature, op, feature.threshold(threshold)?));
        }
        if clauses.is_empty() || clauses.len() > 2 {
            return Err("invalid query range".into());
        }
        Ok(Self::All(clauses))
    }
    pub(super) fn matches(&self, size: (f32, f32), dark: bool) -> bool {
        let (w, h) = size;
        match self {
            Self::Custom(..) => false,
            Self::Named(_, q) => q.matches(size, dark),
            Self::All(list) => list.iter().all(|c| c.matches(size, dark)),
            Self::Any(list) => list.iter().any(|c| c.matches(size, dark)),
            Self::Not(c) => !c.matches(size, dark),
            Self::Constant(v) => *v,
            Self::Dark(v) => *v == dark,
            Self::Portrait(v) => *v == (h >= w),
            Self::Size(f, op, n) => op.check(
                match f {
                    Feature::Width => w,
                    Feature::Height => h,
                    Feature::Ratio => w / h.max(f32::MIN_POSITIVE),
                },
                *n,
            ),
        }
    }
}

#[cfg(test)]
mod tests {
    use crate::ui::Ui;
    #[test]
    fn query_lists_supports_and_ranges() {
        let mut ui=Ui::parse("<Window><Box/></Window>","
        Box{width:10px;height:30px}
        @media print, screen and (500px <= width < 800px) and (orientation:landscape){Box{width:45px}}
        @supports not (unknown:3) and (display:grid) {
            @container (aspect-ratio >= 4/3) or (block-size < 200px){Box{height:20px}}
        }").unwrap();
        for (w, h, bw, bh) in [
            (500., 320., 45., 20.),
            (470., 590., 10., 30.),
            (800., 600., 10., 20.),
        ] {
            ui.try_layout(w, h).unwrap();
            let r = ui.elements()[1].bounds;
            assert_eq!((r.w, r.h), (bw, bh));
        }
    }
}

#[test]
fn theme_overrides_and_context_lengths() {
    use crate::ui::Ui;
    let mut ui = Ui::parse(
        "<Window><Box><Text/></Box></Window>",
        "
        Window{padding: 10px}
        Box{height:1in; width:50vi; color:light-dark(#111111,#eeeeee);background:currentColor}
        Text{color-scheme:light;color:light-dark(green,red); width:50cqi; height:25cqb}
    ",
    )
    .unwrap();
    ui.try_layout(640., 480.).unwrap();
    assert_eq!(ui.computed(1)["background"], "#eeeeeeff");
    assert_eq!(ui.computed(2)["color"], "green");
    assert_eq!(ui.elements()[2].bounds.w, 160.);
    assert_eq!(ui.elements()[2].bounds.h, 24.);
    ui.set_dark(false);
    ui.try_layout(800., 600.).unwrap();
    assert_eq!(ui.elements()[2].bounds.w, 200.);
    assert_eq!(ui.computed(1)["background"], "#111111ff");
}
