//! Local MCP over stdio. A view lives only in this process. No command,
//! compiler include, filesystem path or URL is accepted from the client.
mod build;
mod outline;
mod project;
mod report;
use base64::{Engine, engine::general_purpose::STANDARD};
use canto_canvas::{
    compiler::{Program, schema},
    paint::Canvas,
    ui::Ui,
    window::{Gpu, Scene},
};
use serde_json::{Value, json};
use std::io::{self, BufRead, Read, Write};

const MAX_LINE: u64 = 256 * 1024;
#[derive(Default)]
struct Session {
    project: Option<Program>,
    reference: Option<(u64, image::RgbaImage)>,
    view: Option<Ui>,
    revision: u64,
    size: Option<(u32, u32)>,
    component: Option<(Program, Value)>,
}
fn tools(project: bool) -> Value {
    let sizes = json!({"width":{"type":"integer","minimum":1,"maximum":8192},"height":{"type":"integer","minimum":1,"maximum":8192}});
    let mut input = sizes.clone();
    input["ui"] = json!({"type":"string"});
    input["css"] = json!({"type":"string"});
    input["props"] = json!({"type":"object"});
    let mut catalog = json!({"tools":[
        {"name":"canto_recipe","description":"Get a packaged project example with props and replay steps.","inputSchema":{"type":"object","required":["name"],"properties":{"name":{"enum":canto_canvas::compiler::recipes::NAMES}},"additionalProperties":false}},
        {"name":"canto_outline","description":"Page through retained parent indices, names, labels, roles and actions in paint-independent preorder.","inputSchema":{"type":"object","properties":{"start":{"type":"integer","minimum":0},"limit":{"type":"integer","minimum":1,"maximum":128}},"additionalProperties":false}},
        {"name":"canto_build","description":"Create an in-memory app from a packaged recipe or inline source. Replace unique UI/CSS fragments, validate, then optionally install.","inputSchema":{"type":"object","required":["revision"],"properties":{"revision":{"type":"integer","minimum":0},"recipe":{"type":"string"},"ui":{"type":"string"},"css":{"type":"string"},"props":{"type":"object"},"edits":{"type":"array","maxItems":32,"items":{"type":"object","required":["field","from","to"],"properties":{"field":{"enum":["ui","css"]},"from":{"type":"string"},"to":{"type":"string"}},"additionalProperties":false}},"install":{"type":"boolean"},"maxChanged":{"type":"integer","minimum":0,"maximum":4194304}},"additionalProperties":false}},
        {"name":"canto_schema","description":"List Canto elements, control bindings and CSS names.","inputSchema":{"type":"object","properties":{},"additionalProperties":false}},
        {"name":"canto_validate","description":"Validate inline UI, CSS and optional component props without replacing the current view.","inputSchema":{"type":"object","properties":input,"required":["ui","css"],"additionalProperties":false}},
        {"name":"canto_interact","description":"Drive click, slide, focus, key and expect steps on the current view. Stop at the first failure. Earlier steps persist.","inputSchema":{"type":"object","required":["steps"],"properties":{"steps":{"type":"array","minItems":1,"maxItems":256,"items":{"type":"object","required":["op"],"properties":{"op":{"enum":["click","slide","key","focus","expect"]}}}}},"additionalProperties":false}},
        {"name":"canto_report","description":"Inspect the active tree and layout hints. Optionally record or compare time-zero pixels against this session's reference.","inputSchema":{"type":"object","properties":{"visual":{"enum":["skip","record","compare","clear"]},"tolerance":{"type":"integer","minimum":0,"maximum":255}},"additionalProperties":false}},
        {"name":"canto_snapshot","description":"Render the current view to a PNG in memory. At most 4 megapixels.","inputSchema":{"type":"object","properties":{},"additionalProperties":false}},
        {"name":"canto_set_view","description":"Replace this session's in-memory XML and CSS after validation. Returns a layout summary.","inputSchema":{"type":"object","properties":input,"required":["ui","css"],"additionalProperties":false}},
        {"name":"canto_layout","description":"Measure the current view at a logical viewport size.","inputSchema":{"type":"object","properties":sizes,"additionalProperties":false}},
        {"name":"canto_inspect","description":"Get resolved declarations for an element by ID.","inputSchema":{"type":"object","properties":{"id":{"type":"string"}},"required":["id"],"additionalProperties":false}}
    ]});
    if project {
        let mut fields = sizes;
        fields["props"] = json!({"type":"object"});
        catalog["tools"].as_array_mut().unwrap().push(json!({"name":"canto_validate_project","description":"Validate the project snapshot approved by the launcher. No filesystem access.","inputSchema":{"type":"object","properties":fields,"additionalProperties":false}}));
    }
    catalog
}
impl Session {
    fn png(&mut self) -> Result<Vec<u8>, String> {
        let (width, height) = self.size.ok_or("set a view first")?;
        if width * height > 4_194_304 {
            return Err("snapshot exceeds 4 Mi pixels".into());
        }
        struct Frame<'a>(Canvas, &'a mut Ui);
        impl Scene for Frame<'_> {
            fn render(&mut self, g: &Gpu, t: &wgpu::Texture, scale: f32) {
                self.0.frame(g, t, scale, |c, _| {
                    self.1.draw_at(c, std::time::Duration::ZERO, |_, _| {})
                })
            }
        }
        let mut bytes = vec![];
        let ui = self.view.as_mut().ok_or("set a view first")?;
        canto_canvas::snapshot_to(&mut bytes, width, height, 1., |gpu| {
            Frame(Canvas::new(gpu), ui)
        })
        .map_err(|e| e.to_string())?;
        Ok(bytes)
    }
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
        let (width, height) = self.size.unwrap_or((800, 600));
        let (w, h) = (size("width", width as u64)?, size("height", height as u64)?);
        match p["name"].as_str() {
            Some("canto_validate_project") => {
                let program = self.project.as_ref().ok_or("no project approved")?;
                if let Some(fields) = args.as_object()
                    && fields
                        .keys()
                        .any(|key| !matches!(key.as_str(), "width" | "height" | "props"))
                {
                    return Err("unexpected project argument".into());
                }
                let props = args.get("props").cloned().unwrap_or_else(|| json!({}));
                program.check_preview_budget(&props, 1024)?;
                let mut preview = program.render(&props, None)?;
                preview.try_layout(w, h)?;
                return Ok(
                    json!({"valid":true,"nodes":preview.elements().len(),"schema":program.props_schema(),"width":w,"height":h,"revision":self.revision}),
                );
            }
            Some("canto_interact") => {
                let ui = self.view.as_mut().ok_or("set a view first")?;
                let model = self
                    .component
                    .as_mut()
                    .map(|(program, data)| (&*program, data));
                return ui.drive(&args["steps"], model);
            }
            Some("canto_recipe") => {
                return canto_canvas::compiler::recipes::recipe(value("name")?)
                    .ok_or_else(|| "unknown recipe".into());
            }
            Some("canto_outline") => return self.outline(args),
            Some("canto_build") => return self.build_app(args),
            Some("canto_schema") => return Ok(schema::catalog()),
            Some("canto_report") => return self.report(args),
            Some("canto_snapshot") => {
                let bytes = self.png()?;
                return Ok(
                    json!({"type":"image","mimeType":"image/png","data":STANDARD.encode(bytes)}),
                );
            }
            Some("canto_set_view" | "canto_validate") => {
                let xml = value("ui")?;
                let css = value("css")?;
                let doc = roxmltree::Document::parse(xml).map_err(|e| e.to_string())?;
                if doc.descendants().filter(|n| n.is_element()).count() > 1024
                    || doc.descendants().any(|n| n.ancestors().count() > 64)
                {
                    return Err("view exceeds the session limits".into());
                }
                if doc.descendants().any(|n| n.has_tag_name("Include")) {
                    return Err("only inline templates are supported".into());
                }
                let component =
                    if doc.root_element().has_tag_name("Component") || !args["props"].is_null() {
                        let data = args.get("props").cloned().unwrap_or_else(|| json!({}));
                        let program = Program::parse(xml, css)?;
                        program.check_preview_budget(&data, 1024)?;
                        Some((program, data))
                    } else {
                        None
                    };
                let mut candidate = match &component {
                    Some((program, data)) => program.render(data, None)?,
                    None => Ui::parse(xml, css)?,
                };
                candidate.try_layout(w, h)?;
                if p["name"] == "canto_validate" {
                    return Ok(
                        json!({"valid":true,"nodes":candidate.elements().len(),"revision":self.revision}),
                    );
                }
                self.component = component;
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
        self.size = Some((w as u32, h as u32));
        let ui = self.view.as_ref().unwrap();
        let nodes = ui
            .elements()
            .iter()
            .map(|e| {
                let b = e.bounds;
                json!({"id":e.id,"tag":e.tag,"text":e.text,"checked":e.checked,"value":e.value,"bounds":[b.x,b.y,b.w,b.h]})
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
            Some("tools/list") => tools(self.project.is_some()),
            Some("tools/call") => match self.call(&v["params"]) {
                Ok(image) if v["params"]["name"] == "canto_snapshot" => {
                    json!({"content":[image],"isError":false})
                }
                Ok(data) => {
                    json!({"content":[{"type":"text","text":data.to_string()}],"isError":false})
                }
                Err(e) => json!({"content":[{"type":"text","text":e}],"isError":true}),
            },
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
    let mut session = Session {
        project: project::load(
            &std::env::args_os()
                .skip(1)
                .map(std::path::PathBuf::from)
                .collect::<Vec<_>>(),
        )
        .map_err(io::Error::other)?,
        ..Default::default()
    };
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

#[test]
fn component_validation_is_isolated_and_bounded() {
    let mut s = Session::default();
    let mut request = json!({"name":"canto_validate","arguments":{"ui":"<Component props='rows:strings'><Window><Text each='x in rows'>{x}</Text></Window></Component>","css":"","props":{"rows":["<Box/>"]}}});
    assert_eq!(s.call(&request).unwrap()["nodes"], 2);
    assert!(s.view.is_none());
    request["name"] = json!("canto_set_view");
    assert_eq!(s.call(&request).unwrap()["elements"][1]["text"], "<Box/>");
    request["arguments"]["props"]["rows"] = json!(vec!["a"; 1025]);
    assert!(s.call(&request).is_err());
    request["arguments"]["ui"] = json!("<Include src='private.ui'/>");
    assert!(s.call(&request).is_err());
    assert_eq!(s.revision, 1);
}
#[test]
#[ignore = "requires a GPU"]
fn snapshot_is_a_png_content_block() {
    let mut s = Session::default();
    s.call(&json!({"name":"canto_set_view","arguments":{"ui":"<Window/>","css":"Window{background:red}","width":48,"height":24}})).unwrap();
    let response = s
        .handle(json!({"id":3,"method":"tools/call","params":{"name":"canto_snapshot"}}))
        .unwrap();
    let image = &response["result"]["content"][0];
    assert_eq!(image["type"], "image");
    let png = STANDARD.decode(image["data"].as_str().unwrap()).unwrap();
    let pixels = image::load_from_memory(&png).unwrap().into_rgba8();
    assert_eq!(pixels.dimensions(), (48, 24));
    assert_eq!(pixels.get_pixel(10, 10).0, [255, 0, 0, 255]);
}

#[test]
fn interaction_persists_in_session() {
    let mut s = Session::default();
    s.call(&json!({"name":"canto_set_view","arguments":{"ui":"<Component props='on:bool'><Window><Button id='control' bind-checked='on'>Toggle</Button></Window></Component>","css":"Button{height:32px}","props":{"on":false}}})).unwrap();
    s.call(&json!({"name":"canto_interact","arguments":{"steps":[{"op":"click","id":"control"}]}}))
        .unwrap();
    assert_eq!(
        s.call(&json!({"name":"canto_layout"})).unwrap()["elements"][1]["checked"],
        true
    );
}
