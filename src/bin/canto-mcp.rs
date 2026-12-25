//! Local MCP over stdio. A view lives only in this process. No command,
//! compiler include, filesystem path or URL is accepted from the client.
use canto_canvas::ui::Ui;
use serde_json::{Value, json};
use std::io::{self, BufRead, Read, Write};

const MAX_LINE: u64 = 256 * 1024;
#[derive(Default)]
struct Session {
    view: Option<Ui>,
    revision: u64,
}
fn tools() -> Value {
    let sizes = json!({"width":{"type":"integer","minimum":1,"maximum":8192},"height":{"type":"integer","minimum":1,"maximum":8192}});
    let mut input = sizes.clone();
    input["ui"] = json!({"type":"string"});
    input["css"] = json!({"type":"string"});
    json!({"tools":[
        {"name":"canto_set_view","description":"Replace this session's in-memory XML and CSS after validation. Returns a layout summary.","inputSchema":{"type":"object","properties":input,"required":["ui","css"],"additionalProperties":false}},
        {"name":"canto_layout","description":"Measure the current view at a logical viewport size.","inputSchema":{"type":"object","properties":sizes,"additionalProperties":false}},
        {"name":"canto_inspect","description":"Get resolved declarations for an element by ID.","inputSchema":{"type":"object","properties":{"id":{"type":"string"}},"required":["id"],"additionalProperties":false}}
    ]})
}
impl Session {
    fn call(&mut self, p: &Value) -> Result<Value, String> {
        let args = &p["arguments"];
        let value = |name: &str| {
            args[name]
                .as_str()
                .ok_or_else(|| format!("expected string {name}"))
        };
        let size = |name: &str, fallback: u64| {
            let n = if args[name].is_null() {
                fallback
            } else {
                args[name].as_u64().ok_or("invalid dimension")?
            };
            if (1..=8192).contains(&n) {
                Ok(n as f32)
            } else {
                Err("invalid viewport")
            }
        };
        let (w, h) = (size("width", 800)?, size("height", 600)?);
        match p["name"].as_str() {
            Some("canto_set_view") => {
                let xml = value("ui")?;
                let css = value("css")?;
                let doc = roxmltree::Document::parse(xml).map_err(|e| e.to_string())?;
                if doc.descendants().filter(|n| n.is_element()).count() > 1024
                    || doc.descendants().any(|n| n.ancestors().count() > 64)
                {
                    return Err("view exceeds the session limits".into());
                }
                let mut candidate = Ui::parse(xml, css)?;
                candidate.try_layout(w, h)?;
                self.view = Some(candidate);
                self.revision += 1;
            }
            Some("canto_layout") => self
                .view
                .as_mut()
                .ok_or("set a view first")?
                .try_layout(w, h)?,
            Some("canto_inspect") => {
                let ui = self.view.as_ref().ok_or("set a view first")?;
                let id = value("id")?;
                let index = ui
                    .elements()
                    .iter()
                    .position(|e| e.id == id && !id.is_empty())
                    .ok_or("unknown element ID")?;
                return Ok(json!({"revision":self.revision,"id":id,"style":ui.computed(index)}));
            }
            _ => return Err("unknown tool".into()),
        }
        let ui = self.view.as_ref().unwrap();
        let nodes = ui
            .elements()
            .iter()
            .map(|e| {
                let b = e.bounds;
                json!({"id":e.id,"tag":e.tag,"bounds":[b.x,b.y,b.w,b.h]})
            })
            .collect::<Vec<_>>();
        Ok(json!({"revision":self.revision,"elements":nodes}))
    }
    fn handle(&mut self, v: Value) -> Option<Value> {
        let id = v.get("id")?;
        let result = match v["method"].as_str() {
            Some("initialize") => {
                json!({"protocolVersion":"2025-06-18","serverInfo":{"name":"canto-mcp","version":env!("CARGO_PKG_VERSION")},"capabilities":{"tools":{}}})
            }
            Some("ping") => json!({}),
            Some("tools/list") => tools(),
            Some("tools/call") => {
                let (text, err) = match self.call(&v["params"]) {
                    Ok(data) => (data.to_string(), false),
                    Err(e) => (e, true),
                };
                json!({"content":[{"type":"text","text":text}],"isError":err})
            }
            _ => {
                return Some(
                    json!({"jsonrpc":"2.0","id":id,"error":{"code":-32601,"message":"Method not found"}}),
                );
            }
        };
        Some(json!({"jsonrpc":"2.0","id":id,"result":result}))
    }
}
fn main() -> io::Result<()> {
    let mut input = io::stdin().lock();
    let mut out = io::stdout().lock();
    let mut session = Session::default();
    loop {
        let mut line = Vec::new();
        let n = input
            .by_ref()
            .take(MAX_LINE + 1)
            .read_until(b'\n', &mut line)?;
        if n == 0 {
            return Ok(());
        }
        if n > MAX_LINE as usize {
            return Err(io::Error::other("message exceeds 256 KiB"));
        }
        let response = match serde_json::from_slice(&line) {
            Ok(v) => session.handle(v),
            Err(_) => Some(
                json!({"id":null,"jsonrpc":"2.0","error":{"code":-32700,"message":"Parse error"}}),
            ),
        };
        if let Some(reply) = response {
            writeln!(out, "{reply}")?;
            out.flush()?;
        }
    }
}
#[test]
fn edits_are_validated_and_isolated() {
    let mut s = Session::default();
    let mut p = json!({"name":"canto_set_view","arguments":{"ui":"<Box><Text id='x'>OK</Text></Box>","css":"Text{width:50%}"}});
    assert_eq!(s.call(&p).unwrap()["elements"][1]["bounds"][2], 400.);
    p["arguments"]["ui"] = json!("<Box>");
    assert!(s.call(&p).is_err());
    assert_eq!(
        s.call(&json!({"name":"canto_layout","arguments":{"width":420}}))
            .unwrap()["elements"][1]["bounds"][2],
        210.
    );
    assert_eq!(s.revision, 1);
    assert!(
        s.handle(json!({"method":"notifications/initialized"}))
            .is_none()
    );
    assert!(
        Session::default()
            .call(&json!({"name":"canto_layout"}))
            .is_err()
    );
}
