//! Measure dispatch to queue presentation. --live samples real native input for 15s.
use canto_canvas::{
    paint::Canvas,
    ui::{Pointer, Ui},
    window::{self, Gpu, Scene},
};
use std::time::{Duration, Instant};
use winit::{event::WindowEvent, window::Window};

struct Probe {
    canvas: Canvas,
    ui: Ui,
    start: Instant,
    input: Option<Instant>,
    live: bool,
    count: usize,
}
impl Scene for Probe {
    fn mounted(&mut self, w: &Window) {
        w.request_redraw()
    }
    fn event(&mut self, w: &Window, e: WindowEvent) {
        if self.live
            && matches!(
                e,
                WindowEvent::MouseInput { .. }
                    | WindowEvent::KeyboardInput { .. }
                    | WindowEvent::Touch(_)
            )
        {
            self.input.get_or_insert_with(Instant::now);
            w.request_redraw();
        }
    }
    fn render(&mut self, g: &Gpu, t: &wgpu::Texture, scale: f32) {
        if !self.live {
            self.input = Some(Instant::now());
        }
        self.canvas.frame(g, t, scale, |c, r| {
            self.ui.try_layout(r.w, r.h).unwrap();
            if self.input.is_some() {
                let (x, y) = self.ui.get("go").unwrap().bounds.center();
                self.ui.pointer(x, y, Pointer::Down);
                assert!(self.ui.pointer(x, y, Pointer::Up).is_some());
                self.ui.set_text("count", &self.count.to_string());
                self.ui.try_layout(r.w, r.h).unwrap();
            }
            self.ui.draw(c, |_, _| {});
        });
    }
    fn presented(&mut self) {
        if let Some(input) = self.input.take() {
            println!("{},{}", self.count, input.elapsed().as_nanos());
            self.count += 1;
        }
    }
    fn animating(&self) -> bool {
        !self.live
    }
    fn wake(&mut self, w: &Window) -> Option<Instant> {
        if !self.live {
            return None;
        }
        let end = self.start + Duration::from_secs(15);
        if Instant::now() >= end {
            w.request_redraw();
            None
        } else {
            Some(end)
        }
    }
    fn should_close(&self) -> bool {
        if self.live {
            self.start.elapsed() >= Duration::from_secs(15)
        } else {
            self.count >= 140
        }
    }
}
fn main() -> Result<(), String> {
    let live = std::env::args().any(|a| a == "--live");
    println!("frame,input_to_present_ns");
    window::try_run_windows(
        vec![window::attributes("Canto · Input latency")],
        |g, _| {
            Ok(Probe {
                canvas: Canvas::new(g),
                ui: Ui::parse(
                    "<Window><Button id='go'>Update</Button><Text id='count'>0</Text></Window>",
                    "Window{background:#141423;justify-content:center;align-items:center}Button,Text{width:160px;height:48px;color:white;text-align:center}Button{background:#6455bb}",
                )?,
                start: Instant::now(),
                input: None,
                live,
                count: 0,
            })
        },
    )
}
