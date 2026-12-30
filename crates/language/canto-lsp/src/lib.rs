//! Bounded LSP framing and document queries for Canto markup.
use serde_json::{Value, json};
use std::io::{self, BufRead, Write};
const LIMIT: usize = 8 * 1024 * 1024;
pub fn receive(input: &mut impl BufRead) -> Result<Option<Value>, Box<dyn std::error::Error>> {
    let mut size = None;
    let mut total = 0;
    loop {
        let mut line = String::new();
        let n = std::io::Read::take(&mut *input, 8193).read_line(&mut line)?;
        total += n;
        if n == 0 && total == 0 {
            return Ok(None);
        }
        if n == 0 || total > 8192 {
            return Err("invalid LSP headers".into());
        }
        if line.trim().is_empty() {
            break;
        }
        if let Some((key, value)) = line.split_once(':')
            && key.eq_ignore_ascii_case("Content-Length")
        {
            size = Some(value.trim().parse::<usize>()?);
        }
    }
    let size = size
        .filter(|n| *n <= LIMIT)
        .ok_or("invalid Content-Length")?;
    let mut bytes = vec![0; size];
    input.read_exact(&mut bytes)?;
    Ok(Some(serde_json::from_slice(&bytes)?))
}

pub fn send(out: &mut impl Write, message: Value) -> io::Result<()> {
    let data = serde_json::to_vec(&message)?;
    write!(out, "Content-Length: {}\r\n\r\n", data.len())?;
    out.write_all(&data)?;
    out.flush()
}

pub fn byte_at(text: &str, position: &Value) -> Option<usize> {
    let row = usize::try_from(position["line"].as_u64()?).ok()?;
    let col = usize::try_from(position["character"].as_u64()?).ok()?;
    let line = text.split('\n').nth(row)?;
    let mut units = 0;
    let base = line.as_ptr() as usize - text.as_ptr() as usize;
    for (i, c) in line.char_indices() {
        if units == col {
            return Some(base + i);
        }
        units += c.len_utf16();
    }
    (units == col).then_some(base + line.len())
}
pub fn position(text: &str, byte: usize) -> Value {
    let prefix = &text[..text.floor_char_boundary(byte.min(text.len()))];
    json!({"line":prefix.bytes().filter(|b|*b==b'\n').count(),"character":prefix.rsplit('\n').next().unwrap_or("").encode_utf16().count()})
}
pub fn symbols(text: &str) -> Vec<(&str, &str, usize)> {
    // Keep completion useful while the view following a valid header is incomplete.
    if text.trim_start().starts_with("component ") {
        let mut out = Vec::new();
        if let Some((_, body)) = text.split_once('{') {
            let mut header = body.trim_start();
            while let Some((kind, tail)) = header.split_once(char::is_whitespace) {
                let (name, ty) = match kind {
                    "struct" | "enum" | "fn" => {
                        let Some((head, content)) = tail.split_once('{') else {
                            break;
                        };
                        let Some((_, after)) = content.split_once('}') else {
                            break;
                        };
                        header = after.trim_start();
                        (head.split('(').next().unwrap().trim(), kind)
                    }
                    "prop" | "state" | "resource" | "computed" => {
                        let Some((decl, after)) = tail.split_once(';') else {
                            break;
                        };
                        header = after.trim_start();
                        if kind == "computed" {
                            let Some((name, _)) = decl.split_once('=') else {
                                break;
                            };
                            (name.trim(), "computed")
                        } else {
                            let Some((name, ty)) = decl.split_once(':') else {
                                break;
                            };
                            (name.trim(), ty.split('=').next().unwrap_or_default().trim())
                        }
                    }
                    _ => break,
                };
                if !name.is_empty() && !ty.is_empty() {
                    out.push((name, ty, name.as_ptr() as usize - text.as_ptr() as usize));
                }
            }
        }
        return out;
    }
    let Ok(doc) = roxmltree::Document::parse(text) else {
        return vec![];
    };
    let mut result = vec![];
    let root = doc.root_element();
    if !root.has_tag_name("Component") {
        return result;
    }
    if let Some(a) = root.attribute_node("props") {
        let source = &text[a.range_value()];
        for field in source.split(',') {
            if let Some((name, ty)) = field.split_once(':') {
                let key = name.trim();
                if !key.is_empty() {
                    result.push((
                        key,
                        ty.trim(),
                        key.as_ptr() as usize - text.as_ptr() as usize,
                    ))
                }
            }
        }
    }
    for n in root.children().filter(|n| n.has_tag_name("Prop")) {
        if let (Some(name), Some(ty)) = (n.attribute_node("name"), n.attribute_node("type")) {
            let name = name.range_value();
            result.push((&text[name.clone()], &text[ty.range_value()], name.start))
        }
    }
    result
}
// Only resolve fields in a loop that encloses the cursor. Return byte
// positions in the original XML for conversion to UTF-16 by position().
pub fn row_fields(text: &str, at: usize) -> Option<Vec<(&str, &str, usize)>> {
    let before = text.get(..at)?;
    let (prefix, tail) = before.rsplit_once('.')?;
    let delimiter = |c: char| !c.is_ascii_alphanumeric() && c != '_';
    if tail.contains(delimiter) {
        return None;
    }
    let local = prefix.rsplit(delimiter).next()?;
    let doc = roxmltree::Document::parse(text).ok()?;
    let list = doc
        .descendants()
        .filter(|n| n.is_element() && n.range().contains(&at))
        .filter_map(|n| n.attribute("each")?.split_once(" in "))
        .find(|(v, _)| *v == local)?
        .1;
    let field_attr = doc
        .root_element()
        .children()
        .find(|n| {
            n.has_tag_name("Prop")
                && n.attribute("name") == Some(list)
                && n.attribute("type") == Some("rows")
        })?
        .attribute_node("fields")?;
    let fields = &text[field_attr.range_value()];
    Some(
        fields
            .split(',')
            .filter_map(|pair| {
                let (name, kind) = pair.split_once(':')?;
                let name = name.trim();
                Some((
                    name,
                    kind.trim(),
                    name.as_ptr() as usize - text.as_ptr() as usize,
                ))
            })
            .collect(),
    )
}
pub fn lookup(text: &str, params: &Value, hover: bool) -> Value {
    let Some(i) = byte_at(text, &params["position"]) else {
        return Value::Null;
    };
    let delimiter = |c: char| !c.is_ascii_alphanumeric() && c != '_';
    let left = text[..i].rsplit(delimiter).next().unwrap_or("");
    let right = text[i..].split(delimiter).next().unwrap_or("");
    let word = &text[i - left.len()..i + right.len()];
    for (name, ty, start) in row_fields(text, i).unwrap_or_else(|| symbols(text)) {
        if name == word {
            if hover {
                return json!({"contents":{"kind":"plaintext","value":format!("{name}: {ty}")}});
            }
            return json!({"uri":params["textDocument"]["uri"],"range":{"start":position(text,start),"end":position(text,start+name.len())}});
        }
    }
    Value::Null
}

#[test]
fn positions_count_utf16_code_units() {
    let s = "a\n🍐π";
    assert_eq!(byte_at(s, &position(s, 6)), Some(6));
    assert_eq!(byte_at(s, &json!({"line":1,"character":1})), None);
    assert!(row_fields(s, 3).is_none());
}
#[test]
fn rejects_oversized_frames_before_reading_content() {
    assert!(receive(&mut "Content-Length: 8388609\r\n\r\n".as_bytes()).is_err());
}

#[test]
fn rjx_state_hover_and_definition_are_utf16() {
    let text = "component Card {prop title:String; state count: i32=0; view {<span>🍎{count}";
    let params = json!({"textDocument":{"uri":"file:///a.rjx"},"position":position(text,text.rfind("count").unwrap())});
    assert_eq!(
        lookup(text, &params, true)["contents"]["value"],
        "count: i32"
    );
    assert_eq!(
        lookup(text, &params, false)["range"]["start"],
        position(text, text.find("count").unwrap())
    );
}

#[test]
fn rjx_definition_after_type_and_resource_headers() {
    let src = "component Inbox {struct Msg {id:String} resource msgs:Vec<Msg>; computed len=msgs.len(); fn reset(&mut self){n=0;} view{<span>🍎{len}";
    let params = json!({"position":position(src,src.rfind("len").unwrap())});
    assert_eq!(
        lookup(src, &params, false)["range"]["start"],
        position(src, src.find("len=").unwrap())
    );
    assert_eq!(symbols(src).len(), 4);
}
