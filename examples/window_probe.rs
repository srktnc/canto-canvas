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
}
impl Scene for Probe {
    fn mounted(&mut self, w: &Window) {
        w.request_redraw()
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
        self.frames.get() < 2
    }
    fn should_close(&self) -> bool {
        self.frames.get() >= 2
    }
}
fn main() -> Result<(), String> {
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
            })
        },
    )?;
    if frames.get() != 2 {
        return Err("surface did not present both test frames".into());
    }
    Ok(())
}
