//! Bounded arithmetic and comparison trees. Only validated leaves reach Rust output.
use super::{Model, expr::literal};
pub(super) enum Expr<'a> {
    Leaf(&'a str),
    Binary(&'a str, Box<Self>, Box<Self>),
}
impl<'a> Expr<'a> {
    pub fn parse(input: &'a str, depth: u8) -> Result<Self, String> {
        let s = input.trim();
        if depth > 32 || s.len() > 4096 {
            return Err("expression exceeds RJX limits".into());
        }
        if s.is_empty() {
            return Err("expected expression".into());
        }
        let mut nesting = 0usize;
        let mut split = None;
        let mut i = 0;
        let mut operand = true;
        while i < s.len() {
            let ch = s.as_bytes()[i];
            if !ch.is_ascii() {
                return Err("expected ASCII field or number".into());
            }
            match ch {
                b'(' => nesting += 1,
                b')' => nesting = nesting.checked_sub(1).ok_or("unmatched )")?,
                _ => {}
            }
            if nesting == 0 && !operand {
                let ops = ["==", "!=", "<=", ">=", "<", ">", "+", "-", "*"];
                if let Some(op) = ops.into_iter().find(|op| s[i..].starts_with(op)) {
                    let rank = match op {
                        "*" => 3,
                        "+" | "-" => 2,
                        _ => 1,
                    };
                    if split.is_none_or(|(_, _, old)| rank <= old) {
                        split = Some((i, op, rank));
                    }
                    i += op.len();
                    operand = true;
                    continue;
                }
            }
            if !ch.is_ascii_whitespace() {
                operand = ch == b'(';
            }
            i += 1;
        }
        if nesting != 0 {
            return Err("unclosed (".into());
        }
        if let Some((i, op, _)) = split {
            return Ok(Self::Binary(
                op,
                Box::new(Self::parse(&s[..i], depth + 1)?),
                Box::new(Self::parse(&s[i + op.len()..], depth + 1)?),
            ));
        }
        if let Some(inner) = s.strip_prefix('(').and_then(|v| v.strip_suffix(')')) {
            return Self::parse(inner, depth + 1);
        }
        Ok(Self::Leaf(s))
    }
    fn hint<'b>(&self, model: &'b Model) -> Option<&'b str> {
        match self {
            Self::Leaf(v) => model
                .types
                .get(v.strip_prefix("self.").unwrap_or(v))
                .map(String::as_str),
            Self::Binary(_, a, b) => a.hint(model).or_else(|| b.hint(model)),
        }
    }
    pub fn lower(&self, model: &Model, expected: Option<&str>) -> Result<(String, String), String> {
        match self {
            Self::Leaf(v) => {
                let field = v.strip_prefix("self.").unwrap_or(v);
                if let Some(ty) = model.types.get(field) {
                    if let Some(local) = model.bindings.expressions.get(field) {
                        return Ok((local.clone(), ty.clone()));
                    }
                    if model.records.contains_key(ty) {
                        return Err(format!("expected a member of {field}"));
                    }
                    if ty.starts_with("Vec<") {
                        return Err(format!("use a loop for {field}"));
                    }
                    return Ok((format!("props.{field}"), ty.clone()));
                }
                if let Some((name, member)) = field.split_once('.')
                    && let Some(record) = model.types.get(name).and_then(|ty| model.records.get(ty))
                {
                    let ty = record
                        .get(member)
                        .ok_or_else(|| format!("unknown member {field}"))?;
                    return Ok((format!("props.{field}"), ty.clone()));
                }
                if let Some((name, method)) = field.split_once('.')
                    && method.ends_with("()")
                {
                    let ty = model
                        .types
                        .get(name)
                        .ok_or_else(|| format!("unknown field {name}"))?;
                    let ret = match (ty.as_str(), method) {
                        ("String", "to_uppercase()" | "to_lowercase()") => "String",
                        ("String" | "Vec<String>", "len()") => "usize",
                        ("String" | "Vec<String>", "is_empty()") => "bool",
                        _ => return Err(format!("unsupported method {method} on {ty}")),
                    };
                    let owner = model
                        .bindings
                        .expressions
                        .get(name)
                        .cloned()
                        .unwrap_or_else(|| format!("props.{name}"));
                    return Ok((format!("{owner}.{method}"), ret.into()));
                }
                let ty = expected.unwrap_or(if matches!(*v, "true" | "false") {
                    "bool"
                } else {
                    "i32"
                });
                Ok((literal(ty, v)?, ty.into()))
            }
            Self::Binary(op, a, b) => {
                let arithmetic = matches!(*op, "+" | "-" | "*");
                let hint = self.hint(model).or(expected.filter(|_| arithmetic));
                let (left, ty) = a.lower(model, hint)?;
                let (right, other) = b.lower(model, Some(&ty))?;
                if ty != other
                    || (!matches!(*op, "==" | "!=") && model.enums.contains(&ty))
                    || (arithmetic && !matches!(ty.as_str(), "i32" | "u32" | "f32" | "usize"))
                {
                    return Err(format!("incompatible operands {ty} {op} {other}"));
                }
                let group = |node: &Self, value: String| {
                    if matches!(node, Self::Binary(..)) {
                        format!("({value})")
                    } else {
                        value
                    }
                };
                Ok((
                    format!("{} {op} {}", group(a, left), group(b, right)),
                    if arithmetic { ty } else { "bool".into() },
                ))
            }
        }
    }
}
#[test]
fn honors_grouping_and_rejects_injected_calls() {
    let mut m = Model::default();
    m.types.insert("n".into(), "u32".into());
    assert_eq!(m.expression("(n + 2) * 3").unwrap(), "(props.n + 2) * 3");
    assert_eq!(m.expression("2 + n * 5").unwrap(), "2 + (props.n * 5)");
    assert!(m.expression("n + panic!()").is_err());
    assert!(m.expression(&"n+".repeat(256)).is_err());
}
