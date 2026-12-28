use canto_canvas::{
    input::{Contacts, Gesture},
    paint::*,
    ui::{Action, Pointer, Ui},
    window::{self, Gpu, Scene},
};
use winit::{
    event::{ElementState, MouseButton, WindowEvent},
    keyboard::{Key, NamedKey},
    window::Window,
};
struct Portable {
    view: Ui,
    canvas: Canvas,
    contacts: Contacts,
    cursor: (f32, f32),
    count: i32,
    #[cfg(all(
        feature = "gamepad",
        not(any(target_arch = "wasm32", target_os = "ios", target_os = "android"))
    ))]
    pads: Option<canto_canvas::input::Gamepads>,
    zoom: f32,
    rotation: f32,
}
impl Portable {
    fn new(gpu: &Gpu) -> Self {
        Self {
            view: Ui::parse(include_str!("view.ui"), include_str!("view.css")).unwrap(),
            canvas: Canvas::new(gpu),
            contacts: Default::default(),
            cursor: (0., 0.),
            count: 0,
            #[cfg(all(
                feature = "gamepad",
                not(any(target_arch = "wasm32", target_os = "ios", target_os = "android"))
            ))]
            pads: canto_canvas::input::Gamepads::open().ok(),
            zoom: 1.,
            rotation: 0.,
        }
    }
    fn step(&mut self, delta: i32) {
        self.count = self.count.saturating_add(delta);
        self.view.set_text("count", &self.count.to_string());
        #[cfg(target_arch = "wasm32")]
        if let Some(status) = web_sys::window()
            .and_then(|w| w.document())
            .and_then(|d| d.get_element_by_id("count"))
        {
            status.set_text_content(Some(&self.count.to_string()));
        }
    }
    fn pointer(&mut self, x: f32, y: f32, phase: Pointer) {
        if let Some(Action::Click(k)) = self.view.pointer(x, y, phase) {
            self.step(if k == "plus" { 1 } else { -1 })
        }
    }
}
impl Scene for Portable {
    fn render(&mut self, g: &Gpu, t: &wgpu::Texture, s: f32) {
        self.canvas.frame(g, t, s, |c, r| {
            self.view.layout(r.w, r.h);
            self.view.draw(c, |c, el| {
                let (x, y) = el.bounds.center();
                for i in 0..14 {
                    let a = i as f32 * std::f32::consts::TAU / 14.
                        + self.rotation
                        + self.count as f32 * 0.1;
                    c.dot(
                        x + a.cos() * 38. * self.zoom,
                        y + a.sin() * 38. * self.zoom,
                        3. + i as f32 * 0.25,
                        Color::hsl(0.69 + i as f32 * 0.022, 0.85, 0.76),
                    )
                }
            })
        });
    }
    #[cfg(all(
        feature = "gamepad",
        not(any(target_arch = "wasm32", target_os = "ios", target_os = "android"))
    ))]
    fn wake(&mut self, w: &Window) -> Option<std::time::Instant> {
        use canto_canvas::input::Navigation::*;
        while let Some(n) = self.pads.as_mut()?.poll() {
            match n {
                Previous | Decrease => self.step(-1),
                Next | Increase | Activate => self.step(1),
                Cancel => {
                    self.count = 0;
                    self.step(0)
                }
            }
            w.request_redraw();
        }
        Some(std::time::Instant::now() + std::time::Duration::from_millis(30))
    }
    fn animating(&self) -> bool {
        self.view.animating()
    }
    fn event(&mut self, w: &Window, e: WindowEvent) {
        match e {
            WindowEvent::CursorMoved { position, .. } => {
                let p = position.to_logical::<f32>(w.scale_factor());
                self.cursor = (p.x, p.y);
                self.pointer(p.x, p.y, Pointer::Move)
            }
            WindowEvent::MouseInput {
                button: MouseButton::Left,
                state,
                ..
            } => self.pointer(
                self.cursor.0,
                self.cursor.1,
                if state == ElementState::Pressed {
                    Pointer::Down
                } else {
                    Pointer::Up
                },
            ),
            WindowEvent::Touch(t) => match self.contacts.touch(&t, w.scale_factor()) {
                Some(Gesture::Press(x, y)) => self.pointer(x, y, Pointer::Down),
                Some(Gesture::Drag(x, y)) => self.pointer(x, y, Pointer::Move),
                Some(Gesture::Release(x, y)) => self.pointer(x, y, Pointer::Up),
                Some(Gesture::Cancel) => self.view.cancel(),
                Some(Gesture::Transform { zoom, radians, .. }) => {
                    self.rotation += radians;
                    self.zoom = (self.zoom * zoom).clamp(0.4, 1.45)
                }
                None => return,
            },
            WindowEvent::KeyboardInput { event, .. } if event.state.is_pressed() => {
                match event.logical_key {
                    Key::Named(NamedKey::ArrowLeft) => self.step(-1),
                    Key::Named(NamedKey::ArrowRight) => self.step(1),
                    _ => return,
                }
            }
            WindowEvent::Focused(false) => {
                self.view.cancel();
                self.contacts.cancel()
            }
            _ => return,
        }
        w.request_redraw()
    }
}
#[cfg(target_arch = "wasm32")]
fn main() {
    window::browser::run("canto", Portable::new).unwrap()
}
#[cfg(target_os = "android")]
#[unsafe(no_mangle)]
pub fn android_main(app: winit::platform::android::activity::AndroidApp) {
    window::run_android(app, Portable::new).unwrap()
}
#[cfg(not(any(target_os = "android", target_arch = "wasm32")))]
fn main() {
    window::run_windows(
        vec![Window::default_attributes().with_title("Canto Orbit")],
        |gpu, _| Portable::new(gpu),
    )
    .unwrap()
}
