//! Marea — state and controls in RJX, a procedural print on a native Canvas.
use canto_canvas::{
    paint::{Align, Canvas, Color, Paint, Path, Rect},
    prelude::*,
    shader::{Shader, ShaderParams},
    window::{self, Gpu, Scene},
};
use std::{error::Error, time::Instant};
use winit::{
    dpi::LogicalSize,
    event::{MouseButton, WindowEvent},
    window::Window,
};

#[allow(dead_code, clippy::all)]
mod view {
    include!("view.rs.in");
}

const PALETTES: [[&str; 3]; 3] = [
    ["061c4e", "1250e9", "ff4920"],
    ["40101c", "de3016", "ffa10b"],
    ["052d25", "049475", "f56b4a"],
];
const SAVE_SIZE: (u32, u32) = (1200, 1500);
struct Marea {
    props: view::Props,
    ui: Ui,
    events: Events,
    mouse: (f32, f32),
    mods: ModifiersState,
    canvas: Canvas,
    shader: Shader,
    image: wgpu::Texture,
    clock: Instant,
    elapsed: f32,
    dirty: bool,
    export: bool,
    print_only: bool,
}

fn refresh(ui: &mut Ui, p: &view::Props) {
    view::sync(p, ui);
    for (n, id) in ["blue", "red", "green"].iter().enumerate() {
        ui.set_checked(id, p.palette == n as i32);
    }
    for (id, v) in [("v1", p.swell), ("v2", p.detail), ("v3", p.grain)] {
        ui.set_text(id, &format!("{:.0}%", 100. * v));
    }
}

fn print(c: &mut Canvas, b: Rect, texture: femtovg::ImageId, p: &view::Props) {
    let w = b.w.min(b.h * 0.8);
    let h = w * 1.25;
    let (cx, cy) = b.center();
    c.vg.save();
    c.vg.translate(cx - w * 0.5, cy - h * 0.5);
    c.vg.scale(w / 480., w / 480.);
    let colors = PALETTES[p.palette as usize];
    let navy = Color::hex(colors[0]);
    let white = Color::hex("fbf2dc");
    let paper = Rect::new(0., 0., 480., 600.);
    c.rect(
        paper,
        0.,
        &Paint::image(texture, 0., 0., 480., 600., 0., 1.),
    );
    let text = |c: &mut Canvas, x, y, width, height, s: &str, size, weight, serif, color, align| {
        c.text(
            Rect::new(x, y, width, height),
            s,
            c.font(color, size, weight, serif),
            align,
        )
    };
    text(
        c,
        28.,
        21.,
        280.,
        20.,
        "MAREA     /     KIYI SERİSİ",
        11.,
        680.,
        false,
        navy,
        Align::Left,
    );
    text(
        c,
        309.,
        21.,
        141.,
        20.,
        &format!("NO.  {:03}", p.edition),
        11.,
        650.,
        false,
        navy,
        Align::Right,
    );
    c.rect(Rect::new(29., 51., 421., 1.), 0., &Paint::color(navy));
    text(
        c,
        23.,
        50.,
        360.,
        112.,
        "Gelgit",
        93.,
        400.,
        true,
        navy,
        Align::Left,
    );
    // Three gulls, each stroked with two small arcs.
    for (x, y, k) in [(90., 197., 1.), (123., 183., 0.65), (148., 205., 0.45)] {
        let mut path = Path::new();
        path.move_to(x - 13. * k, y - 4. * k);
        path.bezier_to(x - 7. * k, y - 5. * k, x - 3. * k, y - 2. * k, x, y);
        path.bezier_to(
            x + 5. * k,
            y - 6. * k,
            x + 10. * k,
            y - 7. * k,
            x + 15. * k,
            y - 7. * k,
        );
        c.vg.stroke_path(&path, &Paint::color(navy).with_line_width(1.9 * k));
    }
    text(
        c,
        28.,
        549.,
        220.,
        30.,
        ["Ege", "Kanyon", "Orman"][p.palette as usize],
        20.,
        400.,
        true,
        white,
        Align::Left,
    );
    text(
        c,
        204.,
        549.,
        246.,
        30.,
        "DALGA ARAŞTIRMALARI    /    01",
        10.,
        620.,
        false,
        white,
        Align::Right,
    );
    c.vg.restore();
}
impl Marea {
    fn new(g: &Gpu, props: view::Props, print_only: bool) -> Self {
        let mut canvas = Canvas::new(g);
        let shader = Shader::new(
            g,
            include_str!("tide.wgsl"),
            wgpu::TextureFormat::Rgba8Unorm,
        )
        .unwrap();
        let image = shader
            .image(g, &mut canvas, "tide", SAVE_SIZE.0, SAVE_SIZE.1)
            .unwrap();
        let mut ui = view::render(&props).unwrap();
        refresh(&mut ui, &props);
        Self {
            canvas,
            shader,
            image,
            props,
            ui,
            events: Events::default(),
            mouse: (0., 0.),
            mods: ModifiersState::empty(),
            clock: Instant::now(),
            elapsed: 0.,
            dirty: true,
            export: false,
            print_only,
        }
    }
    fn act(&mut self, a: Action) {
        if view::event(&a) == Some(view::Event::Export) {
            self.export = true;
            return;
        }
        if !view::dispatch(&mut self.props, &a) {
            return;
        }
        if matches!(&a, Action::Click(id) if id == "reset") {
            self.elapsed = 0.;
        }
        if let Action::Click(_) = a {
            self.ui = view::reconcile(&self.props, Some(&self.ui)).unwrap();
        }
        refresh(&mut self.ui, &self.props);
        self.ui.set_text("status", "");
        self.dirty = true;
    }
    fn poster_png(&self, g: &Gpu) -> Result<Vec<u8>, Box<dyn Error>> {
        let mut canvas = Canvas::new(g);
        let (w, h) = SAVE_SIZE;
        let target = canto_canvas::shader::viewport(g, &mut canvas, "export", w, h)?;
        let image = canvas.vg.create_image_from_native_texture(
            self.image.clone(),
            femtovg::ImageInfo::new(
                femtovg::ImageFlags::empty(),
                w as usize,
                h as usize,
                femtovg::PixelFormat::Rgba8,
            ),
        )?;
        canvas.frame(g, &target, 1., |c, b| print(c, b, image, &self.props));
        let pixels = canto_canvas::gpu::read_rgba(g, &target)?;
        let mut bytes = Vec::new();
        let mut encoder = png::Encoder::new(&mut bytes, w, h);
        encoder.set_color(png::ColorType::Rgba);
        encoder.set_depth(png::BitDepth::Eight);
        encoder.write_header()?.write_image_data(&pixels)?;
        Ok(bytes)
    }
    fn save(&self, g: &Gpu) -> Result<String, Box<dyn Error>> {
        let dir = std::env::var_os("HOME")
            .map(std::path::PathBuf::from)
            .map(|h| h.join("Downloads"))
            .filter(|p| p.is_dir())
            .unwrap_or(std::env::current_dir()?);
        let bytes = self.poster_png(g)?;
        for n in 1..=9999 {
            let name = format!("marea-{:03}-{n}.png", self.props.edition);
            match std::fs::File::create_new(dir.join(&name)) {
                Ok(mut f) => {
                    std::io::Write::write_all(&mut f, &bytes)?;
                    println!("{}", dir.join(&name).display());
                    return Ok(name);
                }
                Err(e) if e.kind() == std::io::ErrorKind::AlreadyExists => continue,
                Err(e) => return Err(e.into()),
            }
        }
        Err("Dosya adı bulunamadı".into())
    }
}

impl Scene for Marea {
    fn render(&mut self, g: &Gpu, t: &wgpu::Texture, scale: f32) {
        let dt = self.clock.elapsed().as_secs_f32().min(0.05);
        self.clock = Instant::now();
        if self.props.playing && !self.print_only {
            self.elapsed += dt;
            self.dirty = true;
        }
        let p = &self.props;
        if self.dirty {
            self.shader
                .render(
                    g,
                    &self.image,
                    ShaderParams {
                        time: self.elapsed,
                        scale: p.palette as f32 + 1.,
                        pointer: [p.swell, p.detail],
                        controls: [p.edition as f32 - 1., p.grain],
                    },
                )
                .unwrap();
            self.dirty = false;
        }
        if self.export {
            self.export = false;
            let msg = self.save(g).unwrap_or_else(|e| {
                eprintln!("{e}");
                "Kaydedilemedi".into()
            });
            self.ui.set_text("status", &msg);
        }
        let texture = self.canvas.image("tide").unwrap();
        self.canvas.frame(g, t, scale, |c, b| {
            if self.print_only {
                print(c, b, texture, p);
                return;
            }
            self.ui.layout(b.w, b.h);
            self.ui.draw(c, |c, el| {
                let r = el.bounds;
                match el.id.as_str() {
                    "poster" => {
                        let w = r.w.min(r.h * 0.8);
                        let (x, y) = r.center();
                        let sheet = Rect::new(x - w / 2., y - w * 0.625, w, w * 1.25);
                        c.rect(
                            sheet.inset(-32.),
                            0.,
                            &Paint::box_gradient(
                                sheet.x,
                                sheet.y + 9.,
                                sheet.w,
                                sheet.h,
                                1.,
                                30.,
                                Color::rgba(0, 0, 0, 50),
                                Color::rgba(0, 0, 0, 0),
                            ),
                        );
                        print(c, r, texture, p);
                    }
                    "logo" => {
                        c.rect(
                            r,
                            9.,
                            &Paint::color(Color::hex(canto_canvas::shadcn::LIGHT.primary)),
                        );
                        let mut line = Path::new();
                        for offset in [12., 17., 22.] {
                            let y = r.y + offset;
                            line.move_to(r.x + 6., y);
                            line.bezier_to(r.x + 13., y - 9., r.x + 18., y + 8., r.x + 26., y - 2.);
                        }
                        c.vg.stroke_path(&line, &Paint::color(Color::white()).with_line_width(2.));
                    }
                    "switch" => c.dot(
                        if p.playing {
                            r.x + r.w - 12.
                        } else {
                            r.x + 12.
                        },
                        r.center().1,
                        9.,
                        Color::white(),
                    ),
                    "p0" | "p1" | "p2" => {
                        let index = (el.id.as_bytes()[1] - b'0') as usize;
                        let colors = PALETTES[index];
                        if index == p.palette as usize {
                            let edge = r.inset(-5.);
                            let mut path = Path::new();
                            path.rounded_rect(edge.x, edge.y, edge.w, edge.h, 8.);
                            c.vg.stroke_path(
                                &path,
                                &Paint::color(Color::hex("191919")).with_line_width(2.),
                            );
                        }
                        for (i, hex) in colors.iter().enumerate() {
                            let w = (r.w - 4.) / 3.;
                            c.rect(
                                Rect::new(r.x + i as f32 * (w + 2.), r.y, w, r.h),
                                3.,
                                &Paint::color(Color::hex(hex)),
                            );
                        }
                    }
                    _ => (),
                }
            });
            // Native hit testing stays on the Slider, including its 7 px end stops.
            for id in ["swell", "detail", "grain"] {
                let slider = self.ui.get(id).unwrap();
                let r = slider.bounds;
                let x = r.x + 7. + (r.w - 14.) * slider.value;
                let y = r.center().1;
                let tokens = canto_canvas::shadcn::LIGHT;
                c.rect(
                    Rect::new(x, y - 2., (r.x + r.w - 7. - x).max(0.), 4.),
                    2.,
                    &Paint::color(Color::hex(tokens.border)),
                );
                c.dot(x, y, 7., Color::hex(tokens.primary));
                c.dot(x, y, 5., Color::white());
            }
        });
    }
    fn animating(&self) -> bool {
        self.props.playing || self.ui.animating()
    }
    fn event(&mut self, w: &Window, e: WindowEvent) {
        let action = match e {
            WindowEvent::CursorMoved { position, .. } => {
                let pos = position.to_logical::<f32>(w.scale_factor());
                self.mouse = (pos.x, pos.y);
                w.set_cursor(self.ui.cursor_at(pos.x, pos.y));
                self.events
                    .pointer(&mut self.ui, pos.x, pos.y, Pointer::Move)
            }
            WindowEvent::MouseInput {
                state,
                button: MouseButton::Left,
                ..
            } => self.events.pointer(
                &mut self.ui,
                self.mouse.0,
                self.mouse.1,
                if state.is_pressed() {
                    Pointer::Down
                } else {
                    Pointer::Up
                },
            ),
            WindowEvent::ModifiersChanged(m) => {
                self.mods = m.state();
                return;
            }
            WindowEvent::KeyboardInput { event, .. } if !event.repeat => self.events.key(
                &mut self.ui,
                event.logical_key,
                self.mods,
                event.state.is_pressed(),
            ),
            WindowEvent::Focused(false) => {
                self.events.cancel(&mut self.ui);
                None
            }
            _ => return,
        };
        if let Some(a) = action {
            self.act(a);
        }
        w.request_redraw();
    }
    #[cfg(feature = "desktop")]
    fn accessible_ui(&self) -> Option<&Ui> {
        Some(&self.ui)
    }
    #[cfg(feature = "desktop")]
    fn accessibility_action(&mut self, request: accesskit::ActionRequest) {
        if let Some(a) = self.events.accessibility_action(&mut self.ui, request) {
            self.act(a);
        }
    }
}
fn main() -> Result<(), Box<dyn Error>> {
    let args: Vec<_> = std::env::args().collect();
    if let [_, flag, path] = &args[..] {
        let poster = match flag.as_str() {
            "--snapshot" => false,
            "--poster" => true,
            _ => return Err("use --snapshot or --poster".into()),
        };
        let (w, h) = if poster { SAVE_SIZE } else { (1060, 760) };
        return canto_canvas::snapshot(path, w, h, 1., |g| {
            Marea::new(g, view::Props::default(), poster)
        });
    }
    let attr = window::attributes("Marea · RJX")
        .with_inner_size(LogicalSize::new(1060, 760))
        .with_min_inner_size(LogicalSize::new(720, 680));
    window::run_windows(vec![attr], |g, _| {
        Marea::new(g, view::Props::default(), false)
    })?;
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn rjx_matches_generated_view_and_routes_actions() {
        let compiled = canto_canvas::compiler::compile_rjx(include_str!("Marea.rjx")).unwrap();
        assert_eq!(compiled.rust, include_str!("view.rs.in"));
        let mut p = view::Props::default();
        let mut ui = view::render(&p).unwrap();
        let mut events = Events::default();
        for (id, wanted) in [
            ("red", 1),
            ("green", 2),
            ("blue", 0),
            ("next", 0),
            ("play", 0),
        ] {
            ui.try_layout(720., 680.).unwrap();
            let b = ui.get(id).unwrap().bounds;
            let (x, y) = b.center();
            assert!(b.h > 0. && y < 680.);
            events.pointer(&mut ui, x, y, Pointer::Down);
            let action = events.pointer(&mut ui, x, y, Pointer::Up).unwrap();
            assert!(view::dispatch(&mut p, &action));
            assert_eq!(p.palette, wanted);
            ui = view::reconcile(&p, Some(&ui)).unwrap();
        }
        assert_eq!(p.edition, 2);
        assert!(p.playing);
        for id in ["swell", "detail", "grain"] {
            assert!(view::dispatch(&mut p, &Action::Slide(id.into(), 0.84)));
        }
        assert_eq!((p.swell, p.detail, p.grain), (0.84, 0.84, 0.84));
        assert_eq!(
            view::event(&Action::Click("save".into())),
            Some(view::Event::Export)
        );
        assert!(view::dispatch(&mut p, &Action::Click("reset".into())));
        assert!(p == view::Props::default());
    }

    #[test]
    #[ignore = "requires GPU"]
    fn exported_png_tracks_the_selected_palette() {
        let (g, _) = Gpu::new(&wgpu::Instance::default(), None);
        let mut app = Marea::new(&g, view::Props::default(), false);
        let target =
            canto_canvas::shader::viewport(&g, &mut app.canvas, "preview", 1060, 760).unwrap();
        let mut last = None;
        for id in ["blue", "red", "green"] {
            app.act(Action::Click(id.to_string()));
            app.render(&g, &target, 1.);
            let png = app.poster_png(&g).unwrap();
            let mut reader = png::Decoder::new(std::io::Cursor::new(png))
                .read_info()
                .unwrap();
            let mut pixels = vec![0; reader.output_buffer_size().unwrap()];
            let info = reader.next_frame(&mut pixels).unwrap();
            assert_eq!((info.width, info.height), SAVE_SIZE);
            let sample = &pixels[(1200 * 1330 + 600) * 4..][..3];
            assert_ne!(last.as_deref(), Some(sample));
            last = Some(sample.to_vec());
        }
    }
}
