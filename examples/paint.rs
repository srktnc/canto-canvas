use canto_canvas::{
    paint::*,
    window::{self, Gpu, Scene},
};
struct Title(Canvas);
impl Scene for Title {
    fn render(&mut self, gpu: &Gpu, target: &wgpu::Texture, scale: f32) {
        self.0.frame(gpu, target, scale, |c, r| {
            c.rect(
                r,
                0.,
                &Paint::linear_gradient(
                    0.,
                    0.,
                    r.w,
                    r.h,
                    Color::hex("282047"),
                    Color::hex(canto_canvas::shadcn::DARK.background),
                ),
            );
            c.text(
                r,
                "Canto Canvas",
                c.font(Color::white(), 66., 400., true),
                Align::Center,
            );
        })
    }
}
fn main() {
    if let Some(path) = std::env::args_os().nth(1) {
        return canto_canvas::snapshot(path, 900, 480, 1., |gpu| Title(Canvas::new(gpu))).unwrap();
    }
    window::run("Canto Canvas · Paint", |gpu| Title(Canvas::new(gpu))).unwrap();
}
