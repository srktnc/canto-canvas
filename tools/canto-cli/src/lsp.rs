//! A small standard-input Language Server Protocol endpoint. No filesystem
//! reads from client-controlled URIs, no compiler processes, no network.
use serde_json::{Value, json};
use std::io::{self, BufRead, Write};

const LIMIT: usize = 8 * 1024 * 1024;
fn receive(input: &mut impl BufRead) -> super::Result<Option<Value>> {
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

fn send(out: &mut impl Write, message: Value) -> io::Result<()> {
    let data = serde_json::to_vec(&message)?;
    write!(out, "Content-Length: {}\r\n\r\n", data.len())?;
    out.write_all(&data)?;
    out.flush()
}

fn diagnostics(uri: &str, text: &str) -> Vec<Value> {
    let error = if uri.ends_with(".css") {
        if let Ok(edits) = canto_canvas::compiler::diagnostic::property_suggestions(text)
            && !edits.is_empty()
        {
            return edits.into_iter().map(|e|{
                let line=e.line-1;
                let col=e.column-1;
                json!({"range":{"start":{"line":line,"character":col},"end":{"line":line,"character":col as usize+e.property.encode_utf16().count()}},"severity":1,"source":"canto","message":format!("Unknown CSS property {}. Did you mean {}?",e.property,e.replacement)})
            }).collect();
        }
        canto_canvas::ui::Ui::parse("<Window/>", text)
            .err()
            .map(|e| (0, 0, e))
    } else {
        match roxmltree::Document::parse(text) {
            Err(e) => {
                let loc = e.pos();
                let (row, col) = (loc.row - 1, loc.col - 1);
                let column = text
                    .lines()
                    .nth(row as usize)
                    .unwrap_or("")
                    .chars()
                    .take(col as usize)
                    .map(char::len_utf16)
                    .sum::<usize>();
                Some((row, column, e.to_string()))
            }
            // Project includes require an explicit canto check. A language server
            // should not follow a path embedded in an untrusted editor buffer.
            Ok(doc) if doc.descendants().any(|n| n.has_tag_name("Include")) => None,
            Ok(_) => canto_canvas::compiler::compile(text, "")
                .err()
                .map(|e| (0, 0, e)),
        }
    };
    error
        .into_iter()
        .map(|(row, col, message)| {
            json!({
                "range":{"start":{"line":row,"character":col},"end":{"line":row,"character":col+1}},
                "severity":1,"source":"canto","message":message
            })
        })
        .collect()
}

fn completions(css: bool) -> Vec<Value> {
    if css {
        canto_canvas::compiler::schema::properties()
            .map(|p| {
                json!({
                    "label":p,"kind":10,"detail":"Canto CSS","insertText":format!("{p}: ")
                })
            })
            .collect()
    } else {
        use canto_canvas::compiler::schema::{ATTRIBUTES, TAGS};
        TAGS.iter().chain(ATTRIBUTES).copied().map(|s|json!({"label":s,"kind":if s.starts_with(char::is_uppercase){7}else{10},"detail":"Canto UI"})).collect()
    }
}

fn byte_at(text: &str, position: &Value) -> Option<usize> {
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
fn position(text: &str, byte: usize) -> Value {
    let prefix = &text[..byte];
    json!({"line":prefix.bytes().filter(|b|*b==b'\n').count(),"character":prefix.rsplit('\n').next().unwrap_or("").encode_utf16().count()})
}
fn symbols(text: &str) -> Vec<(&str, &str, usize)> {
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
fn row_fields(text: &str, at: usize) -> Option<Vec<(&str, &str, usize)>> {
    let before = &text[..at];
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
fn lookup(text: &str, params: &Value, hover: bool) -> Value {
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
fn complete(text: &str, params: &Value, css: bool) -> Value {
    if css {
        return Value::Array(completions(true));
    }
    let Some(i) = byte_at(text, &params["position"]) else {
        return Value::Array(completions(false));
    };
    let prefix = &text[..i];
    if prefix.rfind("<Style>") > prefix.rfind("</Style>") {
        return Value::Array(completions(true));
    }
    if let Some(fields) = row_fields(text, i) {
        return Value::Array(
            fields
                .into_iter()
                .map(|(name, ty, _)| json!({"label":name,"kind":5,"detail":ty}))
                .collect(),
        );
    }
    if prefix.rfind('{') > prefix.rfind('}')
        || prefix
            .rsplit(['<', '>'])
            .next()
            .is_some_and(|s| s.ends_with("=\"") || s.ends_with("='"))
    {
        // A partial binding is valid XML text. Attribute edits can temporarily
        // break XML, so also try the complete opening component tag in isolation.
        let mut props = symbols(text);
        let fallback;
        if props.is_empty()
            && let Some((header, _)) = text.split_once('>')
            && header.trim_start().starts_with("<Component")
        {
            fallback = format!("{header}/>");
            props = symbols(&fallback);
        }
        return Value::Array(
            props
                .into_iter()
                .map(|(name, ty, _)| json!({"label":name,"kind":6,"detail":ty}))
                .collect(),
        );
    }
    Value::Array(completions(false))
}

mod ids;
pub fn run(mut input: impl BufRead, mut out: impl Write) -> super::Result<()> {
    let mut buffers = std::collections::HashMap::<String, String>::new();
    let mut shutting_down = false;
    while let Some(msg) = receive(&mut input)? {
        let method = msg["method"].as_str().unwrap_or_default();
        let params = &msg["params"];
        let doc = &params["textDocument"];
        let uri = doc["uri"].as_str().unwrap_or_default();
        let id = &msg["id"];
        let result = match method {
            "initialize" => json!({"capabilities":{
                "textDocumentSync":{"openClose":true,"change":1},"hoverProvider":true,"definitionProvider":true,"referencesProvider":true,"renameProvider":true,
                "completionProvider":{"triggerCharacters":["<","-",":","{"]}
            },"serverInfo":{"name":"Canto Canvas","version":env!("CARGO_PKG_VERSION")}}),
            "shutdown" => {
                shutting_down = true;
                Value::Null
            }
            "exit" => {
                return if shutting_down {
                    Ok(())
                } else {
                    Err("exit before shutdown".into())
                };
            }
            "textDocument/completion" => complete(
                buffers.get(uri).map_or("", String::as_str),
                params,
                uri.ends_with(".css"),
            ),
            "textDocument/definition" | "textDocument/references" | "textDocument/rename" => {
                ids::resolve(&buffers, params, method).unwrap_or_else(|| {
                    if method.ends_with("definition")
                        && let Some(text) = buffers.get(uri)
                    {
                        lookup(text, params, false)
                    } else {
                        Value::Null
                    }
                })
            }
            "textDocument/hover" => buffers
                .get(uri)
                .map_or(Value::Null, |text| lookup(text, params, true)),
            "textDocument/didOpen" | "textDocument/didChange" | "textDocument/didClose" => {
                let text = if method.ends_with("Open") {
                    doc["text"].as_str()
                } else {
                    params["contentChanges"][0]["text"].as_str()
                };
                if let Some(source) = text {
                    buffers.insert(uri.into(), source.into());
                } else {
                    buffers.remove(uri);
                }
                let diagnostics = text.map(|s| diagnostics(uri, s)).unwrap_or_default();
                send(
                    &mut out,
                    json!({"jsonrpc":"2.0","method":"textDocument/publishDiagnostics","params":{"uri":uri,"diagnostics":diagnostics}}),
                )?;
                continue;
            }
            _ if id.is_null() => continue,
            _ => {
                send(
                    &mut out,
                    json!({"jsonrpc":"2.0","id":id,"error":{"code":-32601,"message":"Unsupported method"}}),
                )?;
                continue;
            }
        };
        send(&mut out, json!({"jsonrpc":"2.0","id":id,"result":result}))?;
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn framed_round_trip() {
        let mut data = vec![];
        for request in [
            json!({"id":1,"method":"initialize"}),
            json!({"method":"textDocument/didOpen","params":{"textDocument":{"uri":"file:///a.ui","text":"<Text>é{missing}</Text>"}}}),
            json!({"id":2,"method":"textDocument/completion","params":{"textDocument":{"uri":"file:///style.css"}}}),
            json!({"id":3,"method":"shutdown"}),
            json!({"method":"exit"}),
        ] {
            send(&mut data, request).unwrap()
        }
        let mut out = vec![];
        run(data.as_slice(), &mut out).unwrap();
        let mut response = out.as_slice();
        let mut read = || receive(&mut response).unwrap().unwrap();
        assert_eq!(read()["id"], 1);
        assert!(
            read()["params"]["diagnostics"][0]["message"]
                .as_str()
                .unwrap()
                .contains("missing")
        );
        assert!(
            read()["result"]
                .as_array()
                .unwrap()
                .iter()
                .any(|p| p["label"] == "layout-transition")
        );
        assert_eq!(read()["id"], 3);
        assert!(response.is_empty());
    }
    #[test]
    fn rejects_invalid_content_length() {
        assert!(run("Content-Length: 9876543210\r\n\r\n".as_bytes(), vec![]).is_err());
    }
}

#[test]
fn prop_locations_use_utf16_and_completion_uses_context() {
    let text = "<Component props='gain:f32'><Prop name='title' type='String'/><Text>💡{gain}</Text></Component>";
    let start = text.rfind("gain").unwrap();
    let params = json!({"textDocument":{"uri":"file:///app.ui"},"position":position(text,start+1)});
    assert_eq!(
        lookup(text, &params, false)["range"]["start"],
        position(text, text.find("gain").unwrap())
    );
    assert_eq!(
        lookup(text, &params, true)["contents"]["value"],
        "gain: f32"
    );
    assert_eq!(complete(text, &params, false)[1]["label"], "title");
    assert_eq!(
        byte_at(
            text,
            &json!({"line":0,"character":text.find('💡').unwrap()+1})
        ),
        None
    );
}

#[test]
fn field_completion_is_scoped_and_definitions_point_to_the_record() {
    let text = "<Component><Prop name='books' type='rows' fields='id:String, year:u32'/><Box><Text each='b in books'>💡{b.year}</Text><Text>{b.year}</Text></Box></Component>";
    let pos = |i| json!({"textDocument":{"uri":"file:///app.ui"},"position":position(text,i)});
    let i = text.find("b.year").unwrap() + 2;
    assert_eq!(complete(text, &pos(i), false)[1]["label"], "year");
    assert_eq!(
        lookup(text, &pos(i + 1), true)["contents"]["value"],
        "year: u32"
    );
    assert_eq!(
        lookup(text, &pos(i + 1), false)["range"]["start"],
        position(text, text.find("year").unwrap())
    );
    assert!(lookup(text, &pos(text.rfind("year").unwrap() + 1), true).is_null());
}
