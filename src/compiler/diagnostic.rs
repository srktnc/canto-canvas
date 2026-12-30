//! Suggestions are limited to unambiguous, one-edit declaration names.
//! Never substitute text in a selector, value, comment or inline XML.
use super::*;
use crate::css::Part;
use serde::Serialize;

#[derive(Debug, Serialize)]
pub struct Correction {
    pub line: u32,
    pub column: u32,
    pub property: String,
    pub replacement: String,
    #[serde(skip)]
    start: usize,
}
pub use canto_compiler::vocabulary::suggest_property;
fn declarations<'a>(body: &'a [Part], found: &mut Vec<&'a Part>) {
    let mut start = 0;
    for (index, part) in body.iter().enumerate() {
        match part.raw.as_str() {
            "{" => {
                declarations(&part.children, found);
                start = index + 1;
            }
            ";" => {
                candidate(&body[start..index], found);
                start = index + 1;
            }
            _ => (),
        }
    }
    candidate(&body[start..], found)
}
fn candidate<'a>(parts: &'a [Part], found: &mut Vec<&'a Part>) {
    let mut it = parts.iter().filter(|p| p.raw != " ");
    if let (Some(name), Some(colon)) = (it.next(), it.next())
        && colon.raw == ":"
    {
        found.push(name)
    }
}
/// Return a corrected copy only if it compiles with the original component.
/// Line and column use one-based CSS parser positions (UTF-16 columns).
pub fn corrected_stylesheet(
    view: &Path,
    style: &Path,
) -> Result<(String, Vec<Correction>), String> {
    let css = fs::read_to_string(style).map_err(|e| e.to_string())?;
    let edits = property_suggestions(&css)?;
    let mut copy = css;
    if edits.is_empty() {
        return Err("no unambiguous correction".into());
    }
    for edit in edits.iter().rev() {
        copy.replace_range(
            edit.start..edit.start + edit.property.len(),
            &edit.replacement,
        );
    }
    canto_compiler::compile_with_style::<Sheet>(view, copy.clone())?;
    Ok((copy, edits))
}
/// Identify unambiguous spelling suggestions on an editor buffer without file access.
/// Applying these changes still requires project validation.
pub fn property_suggestions(css: &str) -> Result<Vec<Correction>, String> {
    let parts = tokens(css)?;
    let mut names = vec![];
    for block in parts.iter().filter(|p| p.raw == "{") {
        declarations(&block.children, &mut names)
    }
    let mut edits = Vec::new();
    for part in names {
        let key = part.raw.to_ascii_lowercase();
        let Some(replacement) = suggest_property(&key) else {
            continue;
        };
        let (line, column) = part.location;
        let line_start = css
            .split_inclusive('\n')
            .take(line.saturating_sub(1) as usize)
            .map(str::len)
            .sum::<usize>();
        let mut offset = 0;
        let Some(local) = css[line_start..].char_indices().find_map(|(byte, ch)| {
            let hit = offset + 1 == column as usize;
            offset += ch.len_utf16();
            hit.then_some(byte)
        }) else {
            continue;
        };
        let start = line_start + local;
        if !css[start..].starts_with(&part.raw) {
            continue;
        }
        // Confirm unsupported status on the actual property name rather than
        // assuming the completion catalog lists every accepted extension.
        let probe = format!("Window{{{key}:0}}");
        if !Ui::parse("<Window/>", &probe).is_err_and(|e| e.contains("unsupported CSS:")) {
            continue;
        }
        edits.push(Correction {
            line,
            column,
            property: part.raw.clone(),
            replacement: replacement.into(),
            start,
        });
    }
    Ok(edits)
}

/// ID selectors with one-based UTF-16 locations at the #. Excludes declaration
/// values, quoted strings, comments, attribute tests and at-rule conditions.
pub fn selector_ids(css: &str) -> Result<Vec<(String, u32, u32)>, String> {
    fn selectors(parts: &[Part], out: &mut Vec<(String, u32, u32)>) {
        for part in parts {
            if let Some(name) = part.raw.strip_prefix('#') {
                out.push((name.to_owned(), part.location.0, part.location.1));
            } else if matches!(
                part.raw.as_str(),
                "is(" | "has(" | "not(" | "where(" | "nth-child(" | "nth-last-child("
            ) {
                selectors(&part.children, out)
            }
        }
    }
    fn rules(parts: &[Part], out: &mut Vec<(String, u32, u32)>) {
        let mut start = 0;
        for (i, p) in parts.iter().enumerate() {
            match p.raw.as_str() {
                "{" => {
                    let head = &parts[start..i];
                    if !head.iter().any(|t| t.raw.starts_with('@')) {
                        selectors(head, out)
                    }
                    rules(&p.children, out);
                    start = i + 1;
                }
                ";" => start = i + 1,
                _ => {}
            }
        }
    }
    let mut out = vec![];
    rules(&tokens(css)?, &mut out);
    Ok(out)
}
