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
    fence: bool,
    cpu: Duration,
    wait: Duration,
    submitted: Instant,
    pace: Option<window::FramePacer>,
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
        let start = Instant::now();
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
        self.cpu = start.elapsed();
        let wait = Instant::now();
        if self.fence {
            g.device.poll(wgpu::PollType::wait_indefinitely()).unwrap();
        }
        self.submitted = Instant::now();
        self.wait = if self.fence {
            self.submitted - wait
        } else {
            Duration::ZERO
        };
    }
    fn presented(&mut self) {
        if let Some(input) = self.input.take() {
            let now = Instant::now();
            println!(
                "{},{},{},{},{}",
                self.count,
                (now - input).as_nanos(),
                self.cpu.as_nanos(),
                self.wait.as_nanos(),
                (now - self.submitted).as_nanos()
            );
            self.count += 1;
        }
    }
    fn animating(&self) -> bool {
        !self.live && self.pace.is_none()
    }
    fn wake(&mut self, w: &Window) -> Option<Instant> {
        if !self.live {
            let pace = self.pace.as_mut()?;
            if pace.take_due(Instant::now()) {
                w.request_redraw();
            }
            return Some(pace.deadline());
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
    println!("frame,input_to_present_ns,cpu_ns,fence_ns,present_ns");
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
                pace: std::env::args()
                    .any(|a| a == "--paced")
                    .then(|| window::FramePacer::new(Instant::now(), 120).unwrap()),
                count: 0,
                fence: std::env::args().any(|s| s == "--fence"),
                cpu: Duration::ZERO,
                wait: Duration::ZERO,
                submitted: Instant::now(),
            })
        },
    )
}
