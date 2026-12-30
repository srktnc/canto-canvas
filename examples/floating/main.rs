//! A real transparent native window. No desktop capture or simulated wallpaper.
use canto_canvas::{
    paint::*,
    ui::{Action, Pointer, Ui},
    window::{self, Gpu, Scene},
};
use winit::{
    dpi::{LogicalPosition, LogicalSize},
    event::{ElementState, MouseButton, WindowEvent},
    keyboard::{Key, NamedKey},
    window::{Window, WindowLevel},
};

const W: u32 = 384;
const H: u32 = 142;
struct Float {
    canvas: Canvas,
    ui: Ui,
    pointer: (f32, f32),
    clear: f32,
    pinned: bool,
    close: bool,
    #[cfg(feature = "desktop")]
    pass: Option<canto_canvas::panel::HitRegion>,
    #[cfg(feature = "desktop")]
    snap: Option<std::time::Instant>,
}
impl Float {
    fn new(gpu: &Gpu) -> Self {
        let mut ui = Ui::parse(
            include_str!("panel.ui"),
            &canto_canvas::shadcn::DARK.application(include_str!("panel.css")),
        )
        .unwrap();
        ui.layout(W as f32, H as f32);
        Self {
            canvas: Canvas::new(gpu),
            ui,
            pointer: (-1., -1.),
            clear: 0.55,
            pinned: true,
            close: false,
            #[cfg(feature = "desktop")]
            pass: std::env::args_os()
                .any(|v| v == "--pass-through")
                .then(Default::default),
            #[cfg(feature = "desktop")]
            snap: None,
        }
    }
    fn handle(&mut self, w: &Window, phase: Pointer) {
        let (x, y) = self.pointer;
        let down = phase == Pointer::Down;
        match self.ui.pointer(x, y, phase) {
            Some(Action::Slide(_, v)) => self.clear = v,
            Some(Action::Click(id)) if id == "close" => self.close = true,
            Some(Action::Click(id)) if id == "pin" => {
                self.pinned = !self.pinned;
                w.set_window_level(if self.pinned {
                    WindowLevel::AlwaysOnTop
                } else {
                    WindowLevel::Normal
                });
            }
            _ if down && !self.ui.hovering() => {
                let _ = w.drag_window();
            }
            _ => (),
        }
        w.set_cursor(if self.ui.hovering() {
            self.ui.cursor_at(x, y)
        } else {
            winit::window::CursorIcon::Grab
        });
        w.request_redraw();
    }
}
impl Scene for Float {
    #[cfg(feature = "desktop")]
    fn mounted(&mut self, w: &Window) {
        use canto_canvas::panel::Backdrop;
        let material = std::env::args().find_map(|s| match s.as_str() {
            "--glass" => Some(Backdrop::Glass),
            "--blur" => Some(Backdrop::Blur),
            "--acrylic" => Some(Backdrop::Acrylic),
            "--mica" => Some(Backdrop::Mica),
            _ => None,
        });
        if let Some(m) = material
            && let Err(e) = m.apply(w, 21.)
        {
            eprintln!("Backdrop: {e}")
        }
    }
    #[cfg(feature = "desktop")]
    fn wake(&mut self, w: &Window) -> Option<std::time::Instant> {
        if self.snap.is_some_and(|t| t <= std::time::Instant::now()) {
            self.snap = None;
            canto_canvas::panel::snap(w, 14.);
        }
        let transparent = self.clear >= 0.99;
        let hit = self.pass.as_mut().and_then(|p| {
            p.poll(w, |x, y| {
                if !transparent {
                    return true;
                }
                (0. ..W as f32).contains(&x)
                    && ((0. ..58.).contains(&y) || (105. ..H as f32).contains(&y))
            })
        });
        hit.into_iter().chain(self.snap).min()
    }
    fn should_close(&self) -> bool {
        self.close
    }
    fn render(&mut self, gpu: &Gpu, target: &wgpu::Texture, scale: f32) {
        let ui = &mut self.ui;
        ui.get_mut("value").unwrap().text = format!("{:.0}%", self.clear * 100.);
        ui.get_mut("transparency").unwrap().value = self.clear;
        let pin = ui.get_mut("pin").unwrap();
        pin.text = if self.pinned { "Sabit" } else { "Sabitle" }.into();
        pin.checked = self.pinned;
        let alpha = ((1. - self.clear) * 255.).round() as u8;
        self.canvas.transparent_frame(gpu, target, scale, |c, r| {
            let b = r.inset(1.);
            c.rect(
                b,
                21.,
                &Paint::linear_gradient(
                    0.,
                    0.,
                    b.w,
                    b.h,
                    Color::rgba(36, 26, 66, alpha),
                    Color::rgba(11, 13, 25, alpha),
                ),
            );
            let mut outline = Path::new();
            outline.rounded_rect(b.x, b.y, b.w, b.h, 21.);
            c.vg.stroke_path(
                &outline,
                &Paint::color(Color::rgba(255, 255, 255, alpha.min(95))),
            );
            ui.layout(r.w, r.h);
            ui.draw(c, |c, el| {
                let (x, y) = el.bounds.center();
                if el.id == "cross" {
                    let mut p = Path::new();
                    p.move_to(x - 4., y - 4.);
                    p.line_to(x + 4., y + 4.);
                    p.move_to(x - 4., y + 4.);
                    p.line_to(x + 4., y - 4.);
                    let mut stroke = Paint::color(Color::white());
                    stroke.set_line_width(1.7);
                    c.vg.stroke_path(&p, &stroke);
                } else if el.id == "mark" {
                    for (i, color) in ["ffbd79", "ff9584", "ff84b8", "c4a3ff", "9a8cff"]
                        .iter()
                        .enumerate()
                    {
                        let dy = i as f32 * 2.;
                        let mut p = Path::new();
                        p.move_to(x - 15., y + 4. - dy);
                        p.bezier_to(
                            x - 5.,
                            y - 21. + dy,
                            x + 5.,
                            y + 21. - dy,
                            x + 15.,
                            y - 4. + dy,
                        );
                        let mut stroke = Paint::color(Color::hex(color));
                        stroke.set_line_width(1.7);
                        c.vg.stroke_path(&p, &stroke);
                    }
                }
            })
        })
    }
    fn event(&mut self, w: &Window, event: WindowEvent) {
        match event {
            #[cfg(feature = "desktop")]
            WindowEvent::Moved(_) => {
                self.snap = Some(std::time::Instant::now() + std::time::Duration::from_millis(150))
            }
            WindowEvent::CursorMoved { position, .. } => {
                let p = position.to_logical::<f32>(w.scale_factor());
                self.pointer = (p.x, p.y);
                self.handle(w, Pointer::Move);
            }
            WindowEvent::MouseInput {
                button: MouseButton::Left,
                state,
                ..
            } => self.handle(
                w,
                if state == ElementState::Pressed {
                    Pointer::Down
                } else {
                    Pointer::Up
                },
            ),
            WindowEvent::CursorLeft { .. } | WindowEvent::Focused(false) => {
                self.ui.cancel();
                w.request_redraw()
            }
            WindowEvent::KeyboardInput { event, .. } if event.state.is_pressed() => {
                match event.logical_key {
                    Key::Named(NamedKey::Escape) => self.close = true,
                    Key::Named(NamedKey::ArrowLeft) => self.clear = (self.clear - 0.05).max(0.),
                    Key::Named(NamedKey::ArrowRight) => self.clear = (self.clear + 0.05).min(1.),
                    _ => return,
                }
                w.request_redraw()
            }
            _ => (),
        }
    }
}
fn main() {
    let attrs = Window::default_attributes()
        .with_title("Canto Float")
        .with_transparent(true)
        .with_decorations(false)
        .with_resizable(false)
        .with_window_level(WindowLevel::AlwaysOnTop)
        .with_inner_size(LogicalSize::new(W, H))
        .with_position(LogicalPosition::new(160, 180));
    window::run_windows(vec![attrs], |gpu, _| Float::new(gpu)).unwrap()
}

#[test]
#[ignore = "needs a GPU"]
fn surface_alpha_tracks_slider() {
    use std::{fs, io::Cursor};
    for (i, amount) in [0., 0.55, 1.].into_iter().enumerate() {
        let path = std::env::temp_dir().join(format!("float-test-{}-{i}.png", std::process::id()));
        canto_canvas::snapshot(&path, W, H, 1., |gpu| {
            let mut app = Float::new(gpu);
            app.clear = amount;
            app
        })
        .unwrap();
        let data = fs::read(&path).unwrap();
        fs::remove_file(path).unwrap();
        let mut png = png::Decoder::new(Cursor::new(data)).read_info().unwrap();
        let mut buf = vec![0; png.output_buffer_size().unwrap()];
        png.next_frame(&mut buf).unwrap();
        let a = |x: usize, y: usize| buf[(y * W as usize + x) * 4 + 3];
        assert_eq!(a(0, 0), 0);
        let expected = ((1. - amount) * 255.).round() as u8;
        assert!(
            a(192, 66).abs_diff(expected) <= 1,
            "alpha {}, expected {expected}",
            a(192, 66)
        );
        assert!((95..=125).any(|y| a(180, y) == 255));
    }
}
