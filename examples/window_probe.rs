//! Bounded smoke test for a real desktop window and native surface.
use canto_canvas::{
    paint::Canvas,
    ui::{Action, Pointer, Ui},
    window::{self, Gpu, Scene},
};
use std::{cell::Cell, rc::Rc};
use winit::window::Window;
struct Probe {
    canvas: Canvas,
    ui: Ui,
    frames: Rc<Cell<u8>>,
    mixed: bool,
    initial_scale: f64,
    moved: bool,
    changed: Rc<Cell<bool>>,
}
impl Scene for Probe {
    fn mounted(&mut self, w: &Window) {
        #[cfg(target_os = "linux")]
        if let Ok(expected) = std::env::var("CANTO_EXPECT_DISPLAY") {
            use winit::raw_window_handle::{HasWindowHandle, RawWindowHandle};
            let backend = match w.window_handle().unwrap().as_raw() {
                RawWindowHandle::Xlib(_) | RawWindowHandle::Xcb(_) => "x11",
                RawWindowHandle::Wayland(_) => "wayland",
                _ => "other",
            };
            assert_eq!(backend, expected);
            println!("surface={backend}");
        }
        self.initial_scale = w.scale_factor();
        println!(
            "monitors={} initial_scale={}",
            w.available_monitors().count(),
            self.initial_scale
        );
        w.request_redraw()
    }
    fn wake(&mut self, w: &Window) -> Option<std::time::Instant> {
        if self.mixed && !self.moved && self.frames.get() >= 2 {
            self.moved = true;
            if let Some(m) = w
                .available_monitors()
                .find(|m| m.scale_factor() != self.initial_scale)
            {
                let p = m.position();
                w.set_outer_position(winit::dpi::PhysicalPosition::new(p.x + 42, p.y + 42));
                w.request_redraw();
            }
        }
        None
    }
    fn render(&mut self, g: &Gpu, t: &wgpu::Texture, scale: f32) {
        let frame = self.frames.get();
        self.canvas.frame(g, t, scale, |c, r| {
            assert!(r.w > 0. && r.h > 0. && scale.is_finite());
            self.ui.try_layout(r.w, r.h).unwrap();
            let (x, y) = self.ui.get("test").unwrap().bounds.center();
            self.ui.pointer(x, y, Pointer::Down);
            assert_eq!(
                self.ui.pointer(x, y, Pointer::Up),
                Some(Action::Click("test".into()))
            );
            self.ui.draw(c, |_, _| {});
        });
        if self.moved && (scale - self.initial_scale as f32).abs() > 0.001 {
            self.changed.set(true);
        }
        self.frames.set(frame + 1);
        println!(
            "frame={} pixels={}x{} scale={scale} format={:?}",
            frame + 1,
            t.width(),
            t.height(),
            t.format()
        );
    }
    fn animating(&self) -> bool {
        !self.should_close()
    }
    fn should_close(&self) -> bool {
        self.frames.get() >= 2 && (!self.mixed || self.changed.get() || self.frames.get() >= 90)
    }
}
fn main() -> Result<(), String> {
    let mixed = std::env::args().any(|s| s == "--mixed-dpi");
    let changed = Rc::new(Cell::new(false));
    let frames = Rc::new(Cell::new(0u8));
    window::try_run_windows(
        vec![
            Window::default_attributes()
                .with_title("Canto · Surface check")
                .with_inner_size(winit::dpi::LogicalSize::new(400, 240)),
        ],
        |g, _| {
            Ok(Probe {
                canvas: Canvas::new(g),
                ui: Ui::parse(
                    "<Window><Button id='test'>Canto · Çizim</Button></Window>",
                    "Window{background:#10101a;align-items:center;justify-content:center} Button{width:160px;height:48px;background:#413460;color:white;text-align:center}",
                )?,
                frames: frames.clone(),
                mixed,
                initial_scale: 1.,
                moved: false,
                changed: changed.clone(),
            })
        },
    )?;
    if mixed && !changed.get() {
        return Err("no frame on a second display at a different scale".into());
    }
    if frames.get() < 2 {
        return Err("surface did not present both test frames".into());
    }
    Ok(())
}
