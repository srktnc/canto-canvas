//! A small WGSL graph workspace. Only fixed operations contribute source code.
use super::*;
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
fn compile(g: &Graph) -> Result<String, &'static str> {
    let mut chain = vec![];
    let mut at = 4;
    while let Some(previous) = g.source(at) {
        chain.push(previous);
        at = previous;
    }
    if !matches!(chain.last(), Some(0 | 1)) {
        return Err("Connect Ripple or Embers to Output");
    }
    let mut code = SOURCE.to_owned();
    for node in chain.into_iter().rev() {
        code.push_str(match node {
            0 | 1 if g.source(node).is_some() => return Err("Source nodes cannot take inputs"),
            0 => "rgb+=vec3f(.22,.52,.97)*(.5+.5*sin(52.*r+3.*sin(4.*a+t*2.)-t*9.))*exp(-1.5*r);",
            1 => "rgb+=vec3f(1.,.29,.1)*pow(.5+.5*cos(18.*p.y+4.*sin(8.*p.x+t*4.)),2.)*exp(-r);",
            2 => "rgb=rgb.zxy*vec3f(1.18,.92,1.37)+vec3f(.32,.05,.07)*(.5+.5*cos(6.*a+t));",
            3 => "rgb=1.-rgb;",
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
    pub fn new(gpu: &Gpu, still: bool) -> Self {
        let graph = preset();
        let last = compile(&graph).unwrap();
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
            c.rect(r,0.,&Paint::color(Color::hex("121120")));
            let title=Rect::new(32.,16.,r.w-64.,44.);
            c.text(title,"Material graph",c.font(Color::white(),24.,680.,false),Align::Left);
            c.text(title,&self.status,c.font(Color::hex("8ee5cb"),14.,500.,false),Align::Right);
            let y=r.h*0.50;
            let preview=Rect::new(32.,76.,r.w-64.,y-88.);
            c.rect(preview,16.,&Paint::image(c.image("preview").unwrap(),preview.x,preview.y,preview.w,preview.h,0.,1.));
            self.area=Rect::new(32.,y,r.w-64.,r.h-y-52.);
            c.rect(self.area,16.,&Paint::color(Color::hex("1c1a2f")));
            self.graph.draw(c,self.area);
            c.text(Rect::new(32.,r.h-48.,r.w-64.,40.),"Drag orange to blue to connect    ·    Click a blue port to disconnect    ·    Scroll to zoom    ·    R to reset    ·    E to export WGSL",c.font(Color::hex("b7b4d0"),13.,450.,false),Align::Left);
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
