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
        include_str!("properties.txt")
            .lines()
            .map(|p| {
                json!({
                    "label":p,"kind":10,"detail":"Canto CSS","insertText":format!("{p}: ")
                })
            })
            .collect()
    } else {
        ["Window","Row","Box","Text","Button","Slider","Image","Viewport3D","Canvas","ProjectedScene",
            "Component","Include","Prop","Slot","Fill","Style","name","type","bind-checked","bind-value","id","class","src","on-click","on-slide","each","if"]
            .into_iter().map(|s|json!({"label":s,"kind":if s.starts_with(char::is_uppercase){7}else{10},"detail":"Canto UI"})).collect()
    }
}

pub fn run(mut input: impl BufRead, mut out: impl Write) -> super::Result<()> {
    let mut shutting_down = false;
    while let Some(msg) = receive(&mut input)? {
        let method = msg["method"].as_str().unwrap_or_default();
        let params = &msg["params"];
        let doc = &params["textDocument"];
        let uri = doc["uri"].as_str().unwrap_or_default();
        let id = &msg["id"];
        let result = match method {
            "initialize" => json!({"capabilities":{
                "textDocumentSync":{"openClose":true,"change":1},
                "completionProvider":{"triggerCharacters":["<","-",":"]}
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
            "textDocument/completion" => Value::Array(completions(uri.ends_with(".css"))),
            "textDocument/didOpen" | "textDocument/didChange" | "textDocument/didClose" => {
                let text = if method.ends_with("Open") {
                    doc["text"].as_str()
                } else {
                    params["contentChanges"][0]["text"].as_str()
                };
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
