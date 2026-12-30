//! A small standard-input Language Server Protocol endpoint. No filesystem
//! reads from client-controlled URIs, no compiler processes, no network.
use serde_json::{Value, json};
use std::io::{BufRead, Write};

use canto_lsp::{byte_at, lookup, position, receive, row_fields, send, symbols};
fn diagnostics(uri: &str, text: &str) -> Vec<Value> {
    let error = if uri.ends_with(".rjx") {
        let Err(message) = canto_canvas::compiler::compile_rjx(text) else {
            return Vec::new();
        };
        // Match an exact binding token only. Preserve document-start fallback
        // for errors with no stable source mapping.
        let range = ["unknown text binding ", "unknown field ", "unknown member "]
            .into_iter()
            .find_map(|prefix| {
                let field = message.strip_prefix(prefix)?;
                let start = text.find(&format!("{{{field}}}"))? + 1;
                Some((start, start + field.len()))
            })
            .unwrap_or((0, text.chars().next().map_or(0, char::len_utf8)));
        return vec![
            json!({"range":{"start":position(text,range.0),"end":position(text,range.1)},"severity":1,"source":"canto","message":message}),
        ];
    } else if uri.ends_with(".css") {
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

fn complete(text: &str, params: &Value, css: bool) -> Value {
    if css {
        return Value::Array(completions(true));
    }
    let Some(i) = byte_at(text, &params["position"]) else {
        return Value::Array(completions(false));
    };
    let prefix = &text[..i];
    if params["textDocument"]["uri"]
        .as_str()
        .is_some_and(|uri| uri.ends_with(".rjx"))
    {
        let mut items = if prefix.rfind("style {") > prefix.rfind("view {") {
            completions(true)
        } else {
            completions(false)
        };
        items.extend(
            symbols(text)
                .into_iter()
                .map(|(name, ty, _)| json!({"label":name,"detail":ty,"kind":6})),
        );
        items.extend(
            [
                "component",
                "prop",
                "state",
                "resource",
                "computed",
                "struct",
                "enum",
                "on_mount",
                "on_unmount",
                "Slot",
                "Fill",
                "bind:checked",
                "bind:value",
                "view",
                "style",
                "@click",
                "if",
                "for",
            ]
            .into_iter()
            .map(|word| json!({"label":word,"kind":14})),
        );
        return Value::Array(items);
    }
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

#[test]
fn rjx_buffers_use_the_frontend_and_offer_state_completions() {
    let src = "component A { state n:i32=0; view {<span>{n}</span>} }";
    assert!(diagnostics("file:///a.rjx", src).is_empty());
    assert_eq!(
        diagnostics("file:///a.rjx", &src.replace("{n}", "{missing}")).len(),
        1
    );
    let params = json!({"textDocument":{"uri":"file:///a.rjx"},"position":position(src,src.find("{n}").unwrap()+1)});
    let result = complete(src, &params, false);
    assert!(
        result
            .as_array()
            .unwrap()
            .iter()
            .any(|item| item["label"] == "n")
    );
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
fn rjx_error_span_uses_the_binding_after_multibyte_text() {
    let src = "component App {view{<span>🍏{missing}</span>}}";
    let items = diagnostics("file:///app.rjx", src);
    assert_eq!(
        items[0]["range"]["start"],
        position(src, src.find("missing").unwrap())
    );
}
