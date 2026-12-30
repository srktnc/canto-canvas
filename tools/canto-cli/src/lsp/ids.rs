//! Limit cross-file edits to unambiguous IDs in open sibling UI/CSS buffers.
use super::{Value, byte_at, json, position};
use std::{collections::HashMap, ops::Range};
struct Occurrence<'a> {
    uri: &'a str,
    text: &'a str,
    bytes: Range<usize>,
    definition: bool,
}
impl Occurrence<'_> {
    fn range(&self) -> Value {
        json!({"start":position(self.text,self.bytes.start),"end":position(self.text,self.bytes.end)})
    }
    fn location(&self) -> Value {
        json!({"uri":self.uri,"range":self.range()})
    }
    fn name(&self) -> &str {
        &self.text[self.bytes.clone()]
    }
}
fn simple(s: &str) -> bool {
    s.starts_with(|c: char| c.is_ascii_alphabetic() || c == '_')
        && s.bytes()
            .all(|c| c.is_ascii_alphanumeric() || matches!(c, b'_' | b'-'))
}
pub(super) fn resolve(
    buffers: &HashMap<String, String>,
    params: &Value,
    method: &str,
) -> Option<Value> {
    let uri = params["textDocument"]["uri"].as_str()?;
    let dir = uri.rsplit_once('/')?.0;
    let at = byte_at(buffers.get(uri)?, &params["position"])?;
    let mut hits = vec![];
    for (doc, text) in buffers {
        if doc.rsplit_once('/').is_none_or(|(base, _)| base != dir) {
            continue;
        }
        if doc.ends_with(".ui") {
            let xml = roxmltree::Document::parse(text).ok()?;
            for id in xml.descendants().filter_map(|n| n.attribute_node("id")) {
                let bytes = id.range_value();
                if simple(&text[bytes.clone()]) {
                    hits.push(Occurrence {
                        uri: doc,
                        text,
                        bytes,
                        definition: true,
                    });
                }
            }
        } else if doc.ends_with(".css") {
            for (name, line, column) in
                canto_canvas::compiler::diagnostic::selector_ids(text).ok()?
            {
                if !simple(&name) {
                    continue;
                }
                let start = byte_at(text, &json!({"line":line-1,"character":column}))?;
                if text[start..].starts_with(&name) {
                    hits.push(Occurrence {
                        uri: doc,
                        text,
                        bytes: start..start + name.len(),
                        definition: false,
                    });
                }
            }
        }
    }
    let name = hits
        .iter()
        .find(|hit| hit.uri == uri && (hit.bytes.start..=hit.bytes.end).contains(&at))?
        .name();
    let matching = || hits.iter().filter(|hit| hit.name() == name);
    if matching().filter(|hit| hit.definition).count() != 1 {
        return Some(Value::Null);
    }
    if method.ends_with("definition") {
        return Some(matching().find(|hit| hit.definition)?.location());
    }
    if method.ends_with("references") {
        let include = params["context"]["includeDeclaration"] == true;
        return Some(Value::Array(
            matching()
                .filter(|hit| include || !hit.definition)
                .map(Occurrence::location)
                .collect(),
        ));
    }
    let replacement = params["newName"].as_str()?;
    if !simple(replacement) || hits.iter().any(|h| h.name() == replacement) {
        return Some(Value::Null);
    }
    let mut changes = std::collections::BTreeMap::<&str, Vec<Value>>::new();
    for hit in matching() {
        changes
            .entry(hit.uri)
            .or_default()
            .push(json!({"range":hit.range(),"newText":replacement}));
    }
    Some(json!({"changes":changes}))
}

#[test]
fn rename_excludes_colors_comments_strings_and_other_projects() {
    let ui = "file:///a/app.ui";
    let css = "file:///a/style.css";
    let buffers: HashMap<String, String> = HashMap::from([
        (
            ui.into(),
            "<Window><Text id='abc'/><Box id='box'/></Window>".into(),
        ),
        ("file:///b/app.ui".into(), "<Text id='abc'/>".into()),
        (
            css.into(),
            "/* 💡 #abc */ #abc, :is(#abc) { color:#abc;content:'#abc' }".into(),
        ),
    ]);
    let mut params = json!({"textDocument":{"uri":css},"position":position(&buffers[css],buffers[css].find("#abc,").unwrap()+1),"newName":"label"});
    let query = |p: &Value, m| resolve(&buffers, p, m).unwrap();
    assert_eq!(query(&params, "definition")["uri"], ui);
    assert_eq!(query(&params, "references").as_array().unwrap().len(), 2);
    let edits = query(&params, "rename");
    assert_eq!(edits["changes"][css].as_array().unwrap().len(), 2);
    assert_eq!(edits["changes"][ui][0]["newText"], "label");
    params["newName"] = json!("box");
    assert!(query(&params, "rename").is_null());
    let d = super::diagnostics(css, "Box{\n  widht:10px;\n  heigtt:20px;}");
    assert!(
        d.iter()
            .any(|e| e["range"]["start"] == json!({"line":2,"character":2}))
    );
}
