//! A small WGSL graph workspace. Only fixed operations contribute source code.
use super::*;
use canto_canvas::shadcn::DARK;
use canto_canvas::{
    shader::{Shader, ShaderParams},
    ui::Pointer,
    widgets::graph::{Graph, Node},
};

const SOURCE: &str = r#"fn shade(uv:vec2f)->vec4f{
let p=(uv-.5)*vec2f(1.7,1.);
let t=frame.time*0.42;
let r=length(p);
let a=atan2(p.y,p.x);
var rgb=vec3f(.038,.034,.092);
"#;
fn preset() -> Graph {
    let mut g = Graph::default();
    for (i, (title, at)) in [
        ("Ripple", [36., 78.]),
        ("Embers", [36., 198.]),
        ("Iris", [267., 104.]),
        ("Invert", [267., 224.]),
        ("Output", [494., 146.]),
    ]
    .into_iter()
    .enumerate()
    {
        g.nodes.insert(
            i as u64,
            Node {
                title: title.into(),
                at,
            },
        );
    }
    g.connect(0, 2);
    g.connect(2, 4);
    g
}
const OPS: [&str; 6] = ["Ripple", "Embers", "Iris", "Invert", "Mono", "Posterize"];
#[derive(serde::Serialize, serde::Deserialize)]
#[serde(deny_unknown_fields)]
struct Operation {
    id: u64,
    kind: String,
    at: [f32; 2],
    source: Option<u64>,
}
fn encode(g: &Graph) -> Result<String, String> {
    let ops = g
        .nodes
        .iter()
        .map(|(&id, n)| Operation {
            id,
            kind: n.title.clone(),
            at: n.at,
            source: g.source(id),
        })
        .collect::<Vec<_>>();
    serde_json::to_string_pretty(&ops).map_err(|e| e.to_string())
}
fn decode(source: &str) -> Result<Graph, String> {
    let ops: Vec<Operation> = serde_json::from_str(source).map_err(|e| e.to_string())?;
    if ops.len() > 128 {
        return Err("128 node limit".into());
    }
    let mut g = Graph::default();
    for op in &ops {
        if !(if op.id == 4 {
            op.kind == "Output"
        } else {
            OPS.contains(&op.kind.as_str())
        }) || op.at.iter().any(|n| !n.is_finite() || n.abs() > 1e6)
            || g.nodes.contains_key(&op.id)
        {
            return Err(format!("Invalid material node {}", op.id));
        }
        g.nodes.insert(
            op.id,
            Node {
                title: op.kind.clone(),
                at: op.at,
            },
        );
    }
    if !g.nodes.contains_key(&4) {
        return Err("Missing output".into());
    }
    for op in ops {
        if let Some(id) = op.source
            && !g.connect(id, op.id)
        {
            return Err("Missing or cyclic material link".into());
        }
    }
    Ok(g)
}
fn read(path: &Path) -> Result<Graph, String> {
    if fs::metadata(path).map_err(|e| e.to_string())?.len() > 1024 * 1024 {
        return Err("Graph exceeds 1 MiB".into());
    }
    decode(&fs::read_to_string(path).map_err(|e| e.to_string())?)
}
fn add(g: &mut Graph, kind: &str, point: [f32; 2]) -> bool {
    if !OPS.contains(&kind) || g.nodes.len() >= 128 {
        return false;
    }
    let id = (0..).find(|i| !g.nodes.contains_key(i)).unwrap();
    let at = g.local(point);
    g.nodes.insert(
        id,
        Node {
            title: kind.into(),
            at,
        },
    );
    true
}
fn compile(g: &Graph) -> Result<String, &'static str> {
    let mut chain = vec![];
    let mut at = 4;
    while let Some(previous) = g.source(at) {
        chain.push(previous);
        at = previous;
    }
    if !matches!(
        chain
            .last()
            .and_then(|id| g.nodes.get(id))
            .map(|n| n.title.as_str()),
        Some("Ripple" | "Embers")
    ) {
        return Err("Connect Ripple or Embers to Output");
    }
    let mut code = SOURCE.to_owned();
    for node in chain.into_iter().rev() {
        code.push_str(match g.nodes[&node].title.as_str() {
            "Ripple" | "Embers" if g.source(node).is_some() => {
                return Err("Source nodes cannot take inputs");
            }
            "Ripple" => {
                "rgb+=vec3f(.22,.52,.97)*(.5+.5*sin(52.*r+3.*sin(4.*a+t*2.)-t*9.))*exp(-1.5*r);"
            }
            "Embers" => {
                "rgb+=vec3f(1.,.29,.1)*pow(.5+.5*cos(18.*p.y+4.*sin(8.*p.x+t*4.)),2.)*exp(-r);"
            }
            "Iris" => "rgb=rgb.zxy*vec3f(1.18,.92,1.37)+vec3f(.32,.05,.07)*(.5+.5*cos(6.*a+t));",
            "Invert" => "rgb=1.-rgb;",
            "Mono" => "rgb=vec3f(dot(rgb,vec3f(.2126,.7152,.0722)));",
            "Posterize" => "rgb=floor(clamp(rgb,vec3f(0.),vec3f(1.))*6.)/6.;",
            _ => return Err("Unknown material operation"),
        })
    }
    code.push_str("return vec4f(rgb,1.);}");
    Ok(code)
}

pub struct Material {
    graph: Graph,
    shader: Shader,
    image: wgpu::Texture,
    canvas: Canvas,
    start: Instant,
    cursor: [f32; 2],
    area: Rect,
    active: bool,
    refresh: bool,
    last: String,
    status: String,
    still: bool,
}
impl Material {
    pub fn new(gpu: &Gpu, still: bool, path: Option<&Path>) -> Self {
        let graph = path.map_or_else(|| Ok(preset()), read).unwrap_or_else(|e| {
            eprintln!("{e}");
            std::process::exit(2)
        });
        let last = compile(&graph).unwrap_or_else(|e| {
            eprintln!("{e}");
            std::process::exit(2)
        });
        let shader = Shader::new(gpu, &last, wgpu::TextureFormat::Rgba8Unorm).unwrap();
        let mut canvas = Canvas::new(gpu);
        let image = shader
            .image(gpu, &mut canvas, "preview", 1024, 600)
            .unwrap();
        Self {
            graph,
            shader,
            image,
            canvas,
            start: Instant::now(),
            cursor: [0., 0.],
            area: Rect::default(),
            active: false,
            refresh: false,
            last,
            status: "Live preview".into(),
            still,
        }
    }
}
impl Scene for Material {
    fn animating(&self) -> bool {
        !self.still
    }
    fn render(&mut self, gpu: &Gpu, target: &wgpu::Texture, scale: f32) {
        if std::mem::take(&mut self.refresh) {
            self.status = match compile(&self.graph) {
                Err(e) => e.into(),
                Ok(code) if code == self.last => "Live preview".into(),
                Ok(code) => match self.shader.reload(gpu, &code) {
                    Ok(()) => {
                        self.last = code;
                        "Live preview".into()
                    }
                    Err(e) => e,
                },
            }
        }
        self.shader
            .render(
                gpu,
                &self.image,
                ShaderParams {
                    time: if self.still {
                        1.
                    } else {
                        self.start.elapsed().as_secs_f32()
                    },
                    ..Default::default()
                },
            )
            .unwrap();
        self.canvas.frame(gpu,target,scale,|c,r|{
            c.rect(r,0.,&Paint::color(Color::hex(DARK.background)));
            let title=Rect::new(32.,16.,r.w-64.,44.);
            c.text(title,"Material graph",c.font(Color::white(),24.,680.,false),Align::Left);
            c.text(title,&self.status,c.font(Color::hex(DARK.success),14.,500.,false),Align::Right);
            let y=r.h*0.50;
            let preview=Rect::new(32.,76.,r.w-64.,y-88.);
            c.rect(preview,16.,&Paint::image(c.image("preview").unwrap(),preview.x,preview.y,preview.w,preview.h,0.,1.));
            self.area=Rect::new(32.,y,r.w-64.,r.h-y-52.);
            c.rect(self.area,16.,&Paint::color(Color::hex(DARK.card)));
            self.graph.draw(c,self.area);
            c.text(Rect::new(32.,r.h-48.,r.w-64.,40.),"1 Ripple   2 Embers   3 Iris   4 Invert   5 Mono   6 Posterize    ·    Del remove    ·    S save   O open   R reset   E WGSL",c.font(Color::hex(DARK.muted),13.,450.,false),Align::Left);
        })
    }
    fn event(&mut self, w: &Window, event: WindowEvent) {
        let over = |p: [f32; 2], r: Rect| inside(r, (p[0] + r.x, p[1] + r.y));
        match event {
            WindowEvent::CursorMoved { position, .. } => {
                let p = position.to_logical::<f32>(w.scale_factor());
                self.cursor = [p.x - self.area.x, p.y - self.area.y];
                self.graph.pointer(self.cursor, Pointer::Move);
            }
            WindowEvent::MouseInput {
                button: MouseButton::Left,
                state,
                ..
            } => {
                if state.is_pressed() && over(self.cursor, self.area) {
                    self.active = true;
                    self.graph.pointer(self.cursor, Pointer::Down)
                } else if !state.is_pressed() && self.active {
                    self.active = false;
                    self.graph.pointer(self.cursor, Pointer::Up);
                }
                self.refresh = true;
            }
            WindowEvent::MouseWheel { delta, .. } if over(self.cursor, self.area) => {
                let dy = match delta {
                    MouseScrollDelta::LineDelta(_, n) => n,
                    MouseScrollDelta::PixelDelta(p) => p.y as f32 / 90.,
                };
                self.graph
                    .zoom_at(self.cursor, 1.1f32.powf(dy.clamp(-8., 8.)))
            }
            WindowEvent::KeyboardInput { event, .. }
                if event.state.is_pressed()
                    && !event.repeat
                    && matches!(
                        event.logical_key,
                        Key::Named(NamedKey::Delete | NamedKey::Backspace)
                    ) =>
            {
                for id in self
                    .graph
                    .selected()
                    .filter(|i| *i != 4)
                    .collect::<Vec<_>>()
                {
                    self.graph.remove(id)
                }
                self.refresh = true;
            }
            WindowEvent::KeyboardInput { event, .. }
                if event.state.is_pressed()
                    && !event.repeat
                    && matches!(
                        event.logical_key.as_ref(),
                        Key::Character("1" | "2" | "3" | "4" | "5" | "6" | "s" | "S" | "o" | "O")
                    ) =>
            {
                let Key::Character(k) = event.logical_key.as_ref() else {
                    unreachable!()
                };
                match k {
                    "s" | "S" => {
                        use std::io::Write;
                        if let Some(path) =
                            FileDialog::new().set_file_name("material.json").save_file()
                        {
                            self.status = encode(&self.graph)
                                .and_then(|data| {
                                    fs::File::create_new(path)
                                        .and_then(|mut f| f.write_all(data.as_bytes()))
                                        .map_err(|e| e.to_string())
                                })
                                .map_or_else(|e| e, |_| "Graph saved".into());
                        }
                    }
                    "o" | "O" => {
                        if let Some(path) = FileDialog::new()
                            .add_filter("Material", &["json"])
                            .pick_file()
                        {
                            match read(&path) {
                                Ok(g) => {
                                    self.graph = g;
                                    self.refresh = true;
                                    self.active = false
                                }
                                Err(e) => self.status = e,
                            }
                        }
                    }
                    _ => {
                        let point = if over(self.cursor, self.area) {
                            self.cursor
                        } else {
                            [32., 32.]
                        };
                        if !add(&mut self.graph, OPS[k.parse::<usize>().unwrap() - 1], point) {
                            self.status = "128 node limit".into()
                        }
                    }
                }
            }
            WindowEvent::KeyboardInput { event, .. }
                if event.state.is_pressed()
                    && matches!(event.logical_key.as_ref(), Key::Character("r" | "R")) =>
            {
                self.graph = preset();
                self.refresh = true;
                self.active = false;
            }
            WindowEvent::KeyboardInput { event, .. }
                if event.state.is_pressed()
                    && !event.repeat
                    && matches!(event.logical_key.as_ref(), Key::Character("e" | "E")) =>
            {
                if let Some(path) = FileDialog::new().set_file_name("material.wgsl").save_file() {
                    use std::io::Write;
                    self.status = match fs::File::create_new(path)
                        .and_then(|mut file| file.write_all(self.last.as_bytes()))
                    {
                        Ok(()) => "Saved last valid shader".into(),
                        Err(e) => e.to_string(),
                    }
                }
            }
            WindowEvent::Focused(false) => {
                self.graph.pointer([-1e6, -1e6], Pointer::Up);
                self.active = false;
            }
            _ => return,
        }
        w.request_redraw()
    }
}
#[test]
fn rewiring_changes_code_and_rejects_invalid_source() {
    let mut g = preset();
    let initial = compile(&g).unwrap();
    g.connect(1, 2);
    assert_ne!(compile(&g).unwrap(), initial);
    g.connect(0, 1);
    assert!(compile(&g).is_err());
}

#[test]
fn graph_files_preserve_operations_and_reject_bad_links() {
    let mut g = preset();
    assert!(add(&mut g, "Mono", [200., 150.]));
    assert!(add(&mut g, "Posterize", [420., 200.]));
    assert!(g.connect(2, 5) && g.connect(5, 6) && g.connect(6, 4));
    let code = compile(&g).unwrap();
    assert!(code.contains("floor") && code.contains("dot("));
    let data = encode(&g).unwrap();
    assert_eq!(compile(&decode(&data).unwrap()).unwrap(), code);
    assert!(decode(&data.replace("Mono", "Bogus")).is_err());
    assert!(decode(&data.replace(r#""source": 6"#, r#""source": 4"#)).is_err());
}
