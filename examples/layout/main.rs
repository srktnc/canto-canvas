use canto_canvas::{
    paint::*,
    ui::Ui,
    window::{self, Gpu, Scene},
};
struct Layout(Canvas, Ui);
impl Scene for Layout {
    fn render(&mut self, gpu: &Gpu, target: &wgpu::Texture, scale: f32) {
        self.0.frame(gpu, target, scale, |c, r| {
            self.1.layout(r.w, r.h);
            self.1.draw(c, |_, _| {});
        })
    }
}
fn main() {
    window::run("Canto Canvas · Layout", |gpu| {
        Layout(
            Canvas::new(gpu),
            Ui::parse(
                include_str!("view.ui"),
                &canto_canvas::shadcn::DARK.application(include_str!("style.css")),
            )
            .unwrap(),
        )
    })
    .unwrap();
}
