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
                    Color::hex("0a111c"),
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
    window::run("Canto Canvas · Paint", |gpu| Title(Canvas::new(gpu))).unwrap();
}
