use crate::css::{Part, trim};
use std::collections::HashMap;

pub(crate) const MATH: &[&str] = &[
    "calc(", "min(", "max(", "clamp(", "abs(", "sign(", "hypot(", "mod(", "rem(", "sqrt(", "pow(",
    "exp(", "log(",
];

pub type Vars = HashMap<String, Vec<Part>>;
#[derive(Clone, Copy)]
pub struct Context {
    pub viewport: (f32, f32),
    pub parent: (f32, f32),
    pub container: Option<(f32, f32)>,
    pub font: f32,
    pub root: f32,
    pub dark: bool,
    pub color: crate::paint::Color,
}
impl Default for Context {
    fn default() -> Self {
        Self {
            viewport: (1160., 740.),
            parent: (1160., 740.),
            container: None,
            font: 14.,
            root: 14.,
            dark: true,
            color: crate::paint::Color::white(),
        }
    }
}
impl Context {
    fn relative(&self, s: &str) -> Option<f32> {
        let (w, h) = self.viewport;
        let (cw, ch) = self.container.unwrap_or(self.parent);
        let i = s.trim_end_matches(|c: char| c.is_ascii_alphabetic()).len();
        let factor = match &s[i..] {
            "rem" => self.root,
            "em" => self.font,
            "vw" | "svw" | "lvw" | "dvw" | "vi" | "svi" | "lvi" | "dvi" => w / 100.,
            "vh" | "svh" | "lvh" | "dvh" | "vb" | "svb" | "lvb" | "dvb" => h / 100.,
            "vmin" | "svmin" | "lvmin" | "dvmin" => w.min(h) / 100.,
            "vmax" | "svmax" | "lvmax" | "dvmax" => w.max(h) / 100.,
            "cqi" | "cqw" => cw / 100.,
            "cqb" | "cqh" => ch / 100.,
            "cqmin" => cw.min(ch) / 100.,
            "cqmax" => cw.max(ch) / 100.,
            "in" => 96.,
            "pc" => 16.,
            "pt" => 96. / 72.,
            "cm" => 96. / 2.54,
            "mm" => 96. / 25.4,
            "q" | "Q" => 96. / 101.6,
            _ => return None,
        };
        s[..i].parse::<f32>().ok().map(|n| n * factor)
    }
    pub fn value(&self, parts: &[Part], vars: &Vars, key: &str) -> Result<String, String> {
        let mut budget = 8192usize;
        let expanded = expand(parts, vars, &mut vec![], &mut budget)?;
        let basis = match key {
            "font-size" | "line-height" => self.font,
            "height" | "min-height" | "max-height" | "top" | "bottom" | "block-size"
            | "min-block-size" | "max-block-size" => self.parent.1,
            _ => self.parent.0,
        };
        self.render(&expanded, basis)
    }
    fn render(&self, parts: &[Part], basis: f32) -> Result<String, String> {
        let mut s = String::new();
        for p in parts {
            if p.raw == "light-dark(" {
                let mut pair = p.children.split(|field| field.raw == ",");
                let light = trim(pair.next().unwrap());
                let dark = trim(pair.next().ok_or("missing dark value")?);
                if pair.next().is_some() || light.is_empty() || dark.is_empty() {
                    return Err("expected two light-dark values".into());
                }
                s.push_str(&self.render(if self.dark { dark } else { light }, basis)?);
            } else if p.raw.eq_ignore_ascii_case("currentcolor") {
                let c = self.color;
                s.push_str(&format!(
                    "#{:02x}{:02x}{:02x}{:02x}",
                    (c.r * 255.).round() as u8,
                    (c.g * 255.).round() as u8,
                    (c.b * 255.).round() as u8,
                    (c.a * 255.).round() as u8
                ));
            } else if MATH.contains(&p.raw.as_str()) {
                let (n, dim) = self.math(std::slice::from_ref(p), basis)?;
                s.push_str(&n.to_string());
                if dim {
                    s.push_str("px")
                }
            } else if let Some(v) = self.relative(&p.raw) {
                s.push_str(&format!("{v}px"))
            } else {
                s.push_str(&p.raw);
                if !p.close().is_empty() {
                    s.push_str(&self.render(&p.children, basis)?);
                    s.push_str(p.close())
                }
            }
        }
        Ok(s)
    }
    // Return both the scalar and whether it is a CSS length.
    fn math(&self, parts: &[Part], basis: f32) -> Result<(f32, bool), String> {
        let parts = trim(parts);
        if parts.len() > 256 {
            return Err("calculation too long".into());
        }
        for ops in [["+", "-"], ["*", "/"]] {
            if let Some(i) = parts.iter().rposition(|p| ops.contains(&p.raw.as_str())) {
                let (a, ad) = self.math(&parts[..i], basis)?;
                let (b, bd) = self.math(&parts[i + 1..], basis)?;
                let n = match parts[i].raw.as_str() {
                    "+" if ad == bd => a + b,
                    "-" if ad == bd => a - b,
                    "*" if !(ad && bd) => a * b,
                    "/" if !bd && b != 0. => a / b,
                    _ => return Err("incompatible units or zero divisor".into()),
                };
                if !n.is_finite() {
                    return Err("non-finite CSS result".into());
                }
                return Ok((n, ad || bd));
            }
        }
        let [p] = parts else {
            return Err("missing CSS math operand".into());
        };
        let raw = p.raw.as_str();
        match raw {
            "calc(" | "(" => self.math(&p.children, basis),
            name if MATH.contains(&name) => {
                let mut args = p.children.split(|p| p.raw == ",");
                let (first, dim) = self.math(args.next().unwrap(), basis)?;
                let mut values = vec![first];
                for arg in args {
                    let (v, unit) = self.math(arg, basis)?;
                    if unit != dim {
                        return Err("incompatible units".into());
                    }
                    values.push(v);
                }
                let n = match (raw, values.as_slice()) {
                    ("min(", _) => values.into_iter().reduce(f32::min).unwrap(),
                    ("max(", _) => values.into_iter().reduce(f32::max).unwrap(),
                    ("clamp(", &[lo, v, hi]) => lo.max(v.min(hi)),
                    ("abs(", &[v]) => v.abs(),
                    ("sign(", &[v]) => return Ok((if v == 0. { v } else { v.signum() }, false)),
                    ("hypot(", _) => values.into_iter().fold(0., f32::hypot),
                    ("mod(", &[a, b]) if b != 0. => {
                        let r = a % b;
                        if r != 0. && r.is_sign_negative() != b.is_sign_negative() {
                            r + b
                        } else {
                            r
                        }
                    }
                    ("rem(", &[a, b]) if b != 0. => a % b,
                    ("sqrt(", &[n]) if !dim => n.sqrt(),
                    ("pow(", &[a, b]) if !dim => a.powf(b),
                    ("exp(", &[n]) if !dim => n.exp(),
                    ("log(", &[n]) if !dim => n.ln(),
                    ("log(", &[n, base]) if !dim && base > 0. => n.log(base),
                    _ => return Err(format!("invalid arguments for {raw})")),
                };
                if !n.is_finite() {
                    return Err("non-finite CSS result".into());
                }
                Ok((n, dim))
            }
            _ => {
                if let Some(v) = self.relative(raw) {
                    return Ok((v, true));
                }
                let v = raw
                    .trim_end_matches('%')
                    .trim_end_matches("px")
                    .parse::<f32>()
                    .map_err(|_| format!("invalid CSS operand {raw}"))?;
                if raw.ends_with('%') {
                    Ok((basis * v / 100., true))
                } else {
                    Ok((v, raw.ends_with("px")))
                }
            }
        }
    }
}
/// Resolve variable references in the declaring scope. Leave relative units
/// and other functions intact until the consuming property has its own basis.
pub(crate) fn compute_variables(vars: &mut Vars) -> Result<(), String> {
    fn references(parts: &[Part]) -> bool {
        parts
            .iter()
            .any(|p| p.raw == "var(" || references(&p.children))
    }
    let mut computed = Vec::new();
    let mut budget = 65536;
    for (key, parts) in vars.iter().filter(|(_, parts)| references(parts)) {
        let result = expand(parts, vars, &mut vec![key.clone()], &mut budget);
        if budget == 0 {
            return Err("CSS variable expansion limit".into());
        }
        computed.push((key.clone(), result.ok()));
    }
    for (key, result) in computed {
        if let Some(parts) = result {
            vars.insert(key, parts);
        } else {
            vars.remove(&key);
        }
    }
    Ok(())
}

fn expand(
    parts: &[Part],
    vars: &Vars,
    stack: &mut Vec<String>,
    budget: &mut usize,
) -> Result<Vec<Part>, String> {
    let mut out = vec![];
    for part in parts {
        if *budget == 0 || stack.len() > 48 {
            return Err("CSS variable expansion limit".into());
        }
        *budget -= 1;
        if part.raw == "var(" {
            let mut args = part.children.splitn(2, |p| p.raw == ",");
            let [key] = trim(args.next().unwrap()) else {
                return Err("expected variable name".into());
            };
            let key = &key.raw;
            if !key.starts_with("--") {
                return Err(format!("invalid variable {key}"));
            }
            let resolved = if let Some(v) = vars.get(key).filter(|_| !stack.contains(key)) {
                stack.push(key.clone());
                let result = expand(v, vars, stack, budget);
                stack.pop();
                result
            } else {
                Err(format!("missing or cyclic variable {key}"))
            };
            match (resolved, args.next()) {
                (Ok(v), _) => out.extend(v),
                (Err(_), Some(fallback)) => {
                    out.extend(expand(trim(fallback), vars, stack, budget)?)
                }
                (Err(e), None) => return Err(e),
            }
        } else {
            out.push(Part {
                location: part.location,
                raw: part.raw.clone(),
                children: expand(&part.children, vars, stack, budget)?,
            })
        }
    }
    Ok(out)
}
