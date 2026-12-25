use crate::css::{Part, trim};
use std::collections::HashMap;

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
        let i = s.rfind(|c: char| !c.is_ascii_alphabetic())? + 1;
        let factor = match &s[i..] {
            "rem" => self.root,
            "em" => self.font,
            "vw" | "svw" | "lvw" | "dvw" | "vi" => w / 100.,
            "vh" | "svh" | "lvh" | "dvh" | "vb" => h / 100.,
            "vmin" => w.min(h) / 100.,
            "vmax" => w.max(h) / 100.,
            "cqi" | "cqw" => cw / 100.,
            "cqb" | "cqh" => ch / 100.,
            "cqmin" => cw.min(ch) / 100.,
            "cqmax" => cw.max(ch) / 100.,
            "in" => 96.,
            "pc" => 16.,
            "pt" => 96. / 72.,
            "cm" => 96. / 2.54,
            "mm" => 96. / 25.4,
            "Q" => 96. / 101.6,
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
            } else if matches!(p.raw.as_str(), "calc(" | "min(" | "max(" | "clamp(") {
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
            "min(" | "max(" | "clamp(" => {
                let args = p
                    .children
                    .split(|p| p.raw == ",")
                    .map(|a| self.math(a, basis))
                    .collect::<Result<Vec<_>, _>>()?;
                let dim = args[0].1;
                if args.iter().any(|a| a.1 != dim) {
                    return Err("incompatible units".into());
                }
                let n = match raw {
                    "min(" => args.iter().map(|a| a.0).reduce(f32::min).unwrap(),
                    "max(" => args.iter().map(|a| a.0).reduce(f32::max).unwrap(),
                    _ if args.len() == 3 => args[0].0.max(args[1].0.min(args[2].0)),
                    _ => return Err("clamp needs three arguments".into()),
                };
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
                raw: part.raw.clone(),
                children: expand(&part.children, vars, stack, budget)?,
            })
        }
    }
    Ok(out)
}
