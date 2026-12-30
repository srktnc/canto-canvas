//! Visual regression scene. CSS owns the composition, including the poster art.
use canto_canvas::{
    paint::Canvas,
    snapshot,
    ui::Ui,
    window::{self, Gpu, Scene},
};

struct Gallery(Canvas, Ui);

impl Gallery {
    fn new(gpu: &Gpu) -> Self {
        let mut canvas = Canvas::new(gpu);
        canvas
            .load_image("mark", include_bytes!("mark.svg"))
            .unwrap();
        canvas
            .load_image("aperture", include_bytes!("aperture.svg"))
            .unwrap();
        let ui = Ui::parse(
            include_str!("gallery.ui"),
            &canto_canvas::shadcn::DARK.application(include_str!("gallery.css")),
        )
        .unwrap();
        Self(canvas, ui)
    }
}

impl Scene for Gallery {
    fn render(&mut self, gpu: &Gpu, target: &wgpu::Texture, scale: f32) {
        self.0.frame(gpu, target, scale, |canvas, r| {
            self.1.layout(r.w, r.h);
            self.1.draw(canvas, |_, _| {});
        });
    }
    fn animating(&self) -> bool {
        self.1.animating()
    }
}

fn main() {
    if let Some(path) = std::env::args_os().nth(1) {
        snapshot(path, 1160, 740, 1., Gallery::new).unwrap();
    } else {
        window::run("Canto Canvas · Color Studies", Gallery::new).unwrap();
    }
}

#[test]
fn poster_frames_stay_inside_the_gallery() {
    let mut ui = Ui::parse(
        include_str!("gallery.ui"),
        &canto_canvas::shadcn::DARK.application(include_str!("gallery.css")),
    )
    .unwrap();
    for (w, h) in [(880., 660.), (1160., 740.)] {
        ui.layout(w, h);
        for (poster, subject) in [("solar", "sun"), ("iris", "disc"), ("halo", "ring")] {
            let outer = ui.get_mut(poster).unwrap().bounds;
            let inner = ui.get_mut(subject).unwrap().bounds;
            assert!(
                outer.w > 0.
                    && inner.w > 0.
                    && inner.x >= outer.x
                    && inner.x + inner.w <= outer.x + outer.w,
                "{subject}"
            );
        }
    }
}
