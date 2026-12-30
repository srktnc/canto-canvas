use super::Model;

impl Model {
    pub(super) fn expression(&self, value: &str) -> Result<String, String> {
        let field = value.strip_prefix("self.").unwrap_or(value);
        if let Some((name, method)) = field.split_once('.')
            && method.ends_with("()")
        {
            let ty = self
                .types
                .get(name)
                .ok_or_else(|| format!("unknown field {name}"))?;
            match (ty.as_str(), method) {
                ("String", "to_uppercase()" | "to_lowercase()" | "len()") => {
                    return Ok(format!("props.{name}.{method}"));
                }
                _ => return Err(format!("unsupported method {method} on {ty}")),
            }
        }
        if let Some((pos, op)) = field
            .char_indices()
            .find(|(_, c)| matches!(c, '+' | '-' | '*'))
        {
            let name = field[..pos].trim();
            let rhs = field[pos + 1..].trim();
            let ty = self
                .types
                .get(name)
                .ok_or_else(|| format!("unknown field {name}"))?;
            if !matches!(ty.as_str(), "i32" | "usize" | "u32" | "f32") {
                return Err(format!("{name} must be numeric"));
            }
            let rhs = if self.types.get(rhs) == Some(ty) {
                format!("props.{rhs}")
            } else {
                literal(ty, rhs)?
            };
            return Ok(format!("props.{name} {op} {rhs}"));
        }
        if !self.types.contains_key(field) {
            return Err(format!("unknown field {field}"));
        }
        Ok(format!("props.{field}"))
    }
    pub(super) fn interpolate(&mut self, value: &str) -> Result<String, String> {
        let mut text = String::new();
        let mut rest = value;
        while let Some((before, tail)) = rest.split_once('{') {
            text.push_str(before);
            let (name, after) = tail.split_once('}').ok_or("unclosed RJX binding")?;
            let name = name.trim();
            if name.contains(['(', ')', '+', '*', '-']) || name.starts_with("self.") {
                let rust = self.expression(name)?;
                self.bindings.expressions.insert(name.into(), rust);
            }
            text.push('{');
            text.push_str(name);
            text.push('}');
            rest = after;
        }
        text.push_str(rest);
        Ok(text)
    }
}
pub(super) fn literal(ty: &str, value: &str) -> Result<String, String> {
    let invalid = || format!("expected {ty} literal, found {value:?}");
    Ok(match ty {
        "bool" => value.parse::<bool>().map_err(|_| invalid())?.to_string(),
        "String" => {
            let text = value
                .strip_prefix('"')
                .and_then(|s| s.strip_suffix('"'))
                .filter(|s| !s.contains(['"', '\\']))
                .ok_or_else(invalid)?;
            format!("{text:?}.to_owned()")
        }
        "i32" => value.parse::<i32>().map_err(|_| invalid())?.to_string(),
        "u32" => value.parse::<u32>().map_err(|_| invalid())?.to_string(),
        "usize" => value.parse::<usize>().map_err(|_| invalid())?.to_string(),
        "f32" => {
            let n = value.parse::<f32>().map_err(|_| invalid())?;
            if !n.is_finite() {
                return Err(invalid());
            }
            format!("{n:?}f32")
        }
        _ => return Err(invalid()),
    })
}

#[test]
fn type_checks_before_emission() {
    let mut model = Model::default();
    model.types.insert("count".into(), "u32".into());
    model.types.insert("title".into(), "String".into());
    assert_eq!(model.expression("count + 2").unwrap(), "props.count + 2");
    assert_eq!(
        model.expression("self.title.to_uppercase()").unwrap(),
        "props.title.to_uppercase()"
    );
    for bad in [
        "count - title",
        "count * 1; panic!()",
        "count.unknown()",
        "title + 2",
    ] {
        assert!(model.expression(bad).is_err());
    }
}

impl Model {
    pub(super) fn assign(&self, body: &str) -> Result<String, String> {
        let mut statements = String::new();
        for statement in body.trim_end_matches(';').split(';') {
            let (left, right) = statement
                .split_once('=')
                .ok_or("expected a state assignment")?;
            let left = left.trim();
            let (left, op) = if let Some(name) = left.strip_suffix('+') {
                (name, "+=")
            } else if let Some(name) = left.strip_suffix('-') {
                (name, "-=")
            } else {
                (left, "=")
            };
            let left = left.trim();
            let name = left.strip_prefix("self.").unwrap_or(left);
            if !self.states.contains(name) {
                return Err(format!("{name} is not mutable state"));
            }
            let ty = &self.types[name];
            if op != "=" && matches!(ty.as_str(), "bool" | "String") {
                return Err(format!("invalid {op} on {ty}"));
            }
            let value = right.trim();
            let right = if ty == "bool"
                && (value == format!("!{name}") || value == format!("!self.{name}"))
            {
                format!("!props.{name}")
            } else {
                literal(ty, value)?
            };
            statements.push_str(&format!("props.{name} {op} {right};"));
        }
        Ok(statements)
    }
}
