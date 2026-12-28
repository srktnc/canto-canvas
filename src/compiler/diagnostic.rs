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
fn close(a: &[u8], b: &[u8]) -> bool {
    if a.len().abs_diff(b.len()) > 1 || a == b {
        return false;
    }
    let i = a.iter().zip(b).take_while(|(x, y)| x == y).count();
    if a.len() != b.len() {
        let (short, long) = if a.len() < b.len() { (a, b) } else { (b, a) };
        short[i..] == long[i + 1..]
    } else {
        a[i + 1..] == b[i + 1..]
            || i + 1 < a.len() && a[i] == b[i + 1] && a[i + 1] == b[i] && a[i + 2..] == b[i + 2..]
    }
}
pub fn suggest_property(name: &str) -> Option<&'static str> {
    if name.starts_with("--") || !name.is_ascii() || schema::properties().any(|p| p == name) {
        return None;
    }
    let mut choices = schema::properties().filter(|p| close(name.as_bytes(), p.as_bytes()));
    let candidate = choices.next()?;
    choices.next().is_none().then_some(candidate)
}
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
    let parts = tokens(&css)?;
    let mut names = vec![];
    for block in parts.iter().filter(|p| p.raw == "{") {
        declarations(&block.children, &mut names)
    }
    let mut edits = Vec::new();
    let mut copy = css.clone();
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
    if edits.is_empty() {
        return Err("no unambiguous correction".into());
    }
    for edit in edits.iter().rev() {
        copy.replace_range(
            edit.start..edit.start + edit.property.len(),
            &edit.replacement,
        );
    }
    let mut doc = Template {
        css: copy.clone(),
        ..Default::default()
    };
    let xml = doc.file(view, &mut Slots::default())?;
    doc.generate(xml)?;
    Ok((copy, edits))
}
