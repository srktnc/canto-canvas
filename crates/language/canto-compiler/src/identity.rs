//! Keyed row identity and compiled node stream.
use std::fmt::Write as _;
/// Input to Ui::from_compiled. Generated files supply these in preorder.
#[doc(hidden)]
pub struct CompiledNode<'a> {
    pub depth: usize,
    pub tag: &'a str,
    pub id: std::borrow::Cow<'a, str>,
    pub src: &'a str,
    pub text: String,
    pub disabled: bool,
    pub rules: Vec<usize>,
}

/// Address a named control in a keyed loop. Supply outer keys first.
/// Length prefixes keep arbitrary UTF-8 and nested keys unambiguous.
pub fn row_id(id: &str, keys: &[&str]) -> String {
    let mut result = format!("@{}:{id}", id.len());
    for key in keys {
        write!(result, "{}:{key}", key.len()).unwrap();
    }
    result
}

/// Recover the row path of an event target for the given template ID.
pub fn row_keys<'a>(target: &'a str, id: &str) -> Option<Vec<&'a str>> {
    let mut tail = target.strip_prefix(&row_id(id, &[]))?;
    let mut keys = vec![];
    while !tail.is_empty() {
        let (len, data) = tail.split_once(':')?;
        let (key, rest) = data.split_at_checked(len.parse().ok()?)?;
        keys.push(key);
        tail = rest;
    }
    (!keys.is_empty()).then_some(keys)
}

#[doc(hidden)]
pub fn validate_keys(keys: &[String]) -> Result<(), String> {
    validate_row_keys(keys.iter().map(String::as_str))
}

#[doc(hidden)]
pub fn validate_row_keys<'a>(keys: impl Iterator<Item = &'a str>) -> Result<(), String> {
    let mut seen = std::collections::HashSet::with_capacity(keys.size_hint().0);
    for key in keys {
        if key.trim().is_empty() {
            return Err("empty row key".into());
        }
        if !seen.insert(key) {
            return Err(format!("duplicate row key {key:?}"));
        }
    }
    Ok(())
}
