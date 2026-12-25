mod art;
use canto_canvas::{
    paint::*,
    snapshot,
    window::{self, Gpu, Scene},
};
use std::time::Instant;
struct Studio {
    canvas: Canvas,
    art: art::Art,
    last: Instant,
}
impl Studio {
    fn new(gpu: &Gpu) -> Self {
        Self {
            canvas: Canvas::new(gpu),
            art: art::Art::default(),
            last: Instant::now(),
        }
    }
}
impl Scene for Studio {
    fn render(&mut self, gpu: &Gpu, target: &wgpu::Texture, scale: f32) {
        let now = Instant::now();
        self.art.advance((now - self.last).as_secs_f32());
        self.last = now;
        self.canvas
            .frame(gpu, target, scale, |c, r| self.art.draw(c, r));
    }
    fn animating(&self) -> bool {
        true
    }
}
fn main() {
    let mut args = std::env::args_os().skip(1);
    if args.next().as_deref() == Some(std::ffi::OsStr::new("--snapshot")) {
        let path = args.next().expect("expected a PNG path");
        let form = match args.next().as_deref().and_then(|x| x.to_str()) {
            Some("orbit") => art::Form::Orbit,
            Some("bloom") => art::Form::Bloom,
            _ => art::Form::Wave,
        };
        snapshot(path, 860, 580, 1., |gpu| {
            let mut app = Studio::new(gpu);
            app.art.form = form;
            app.art.speed = 0.;
            app
        })
        .unwrap()
    } else {
        window::run("Canto Canvas", Studio::new).unwrap()
    }
}
