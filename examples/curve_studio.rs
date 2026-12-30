//! Interactive curve and gradient editing. Supply a PNG path for an offscreen still.
use canto_canvas::{
    choreography::Timeline,
    paint::{Align, Canvas, Color, Rect},
    snapshot,
    widgets::{CurveEditor, GradientEditor, Widgets},
    window::{self, Gpu, Scene},
};
use winit::{event::WindowEvent, window::Window};
struct Study {
    canvas: Canvas,
    widgets: Widgets,
    curve: CurveEditor,
    ramp: GradientEditor,
    dirty: bool,
}
impl Study {
    fn new(g: &Gpu) -> Self {
        let mut track = Timeline::default();
        for (t, v) in [
            (0., 0.15),
            (0.22, 0.8),
            (0.45, 0.42),
            (0.8, 0.93),
            (1., 0.25),
        ] {
            track.key(t, v, "ease-in-out").unwrap()
        }
        let mut curve = CurveEditor::new(track, Rect::new(0., 0., 1., 1.));
        curve.time = 0.4;
        curve.snap = Some(0.01);
        let ramp = GradientEditor::new(vec![
            (0., Color::hex("6de6ce")),
            (0.45, Color::hex("8781fa")),
            (0.8, Color::hex("f283b1")),
            (1., Color::hex("ffb269")),
        ])
        .unwrap();
        Self {
            canvas: Canvas::new(g),
            widgets: canto_canvas::design::themed_widgets(canto_canvas::shadcn::DARK),
            curve,
            ramp,
            dirty: false,
        }
    }
}
impl Scene for Study {
    fn render(&mut self, g: &Gpu, target: &wgpu::Texture, scale: f32) {
        self.dirty = false;
        self.canvas.frame(g, target, scale, |c, r| {
            self.widgets.draw(c, r, |p| {
                let ink = p.theme.ink;
                let muted = p.theme.muted;
                p.fill(r, 0., Color::hex(canto_canvas::shadcn::DARK.background));
                let w = (r.w - 84.) / 2.;
                let right = r.w / 2. + 10.;
                let area = Rect::new(32., 80., r.w - 64., r.h - 440.);
                p.text(
                    Rect::new(32., 15., w, 52.),
                    "Curve studio",
                    ink,
                    26.,
                    Align::Left,
                );
                p.text(
                    Rect::new(right, 15., w, 52.),
                    "CANTO    /    MOTION LAB",
                    muted,
                    13.,
                    Align::Right,
                );
                p.fill(area, 16., p.theme.panel);
                for i in 0..64 {
                    let t = i as f32 / 63.;
                    let v = self.curve.track.sample(t);
                    let h = (area.h - 58.) * v;
                    let dx = (area.w - 56.) / 64.;
                    p.fill(
                        Rect::new(
                            area.x + 28. + dx * i as f32,
                            area.y + area.h - 28. - h,
                            dx * 0.66,
                            h,
                        ),
                        dx * 0.33,
                        self.ramp.sample(t),
                    );
                }
                let top = area.y + area.h + 20.;
                for (x, name) in [(32., "01     Envelope"), (right, "02     Color stops")] {
                    p.text(Rect::new(x, top, w, 32.), name, ink, 18., Align::Left);
                }
                let b = Rect::new(32., top + 46., w, 178.);
                self.dirty |= self.curve.draw(p, 10, b);
                self.dirty |= self
                    .ramp
                    .draw(p, [20, 21, 22, 23, 24], Rect { x: right, ..b });
                let y = top + 244.;
                if p.button(30, Rect::new(32., y, 124., 34.), "Insert key") {
                    let at = self.curve.time;
                    self.dirty |= self
                        .curve
                        .insert(self.curve.track.sample(at), "ease-in-out")
                        .is_ok();
                }
                if p.button(31, Rect::new(166., y, 132., 34.), "Remove key")
                    && self.curve.track.points().len() > 2
                {
                    self.dirty |= self.curve.remove_selected();
                }
                if p.button(32, Rect::new(right, y, 140., 34.), "Remove stop") {
                    self.dirty |= self.ramp.remove_selected()
                }
                p.text(
                    Rect::new(right + 150., y, w - 150., 34.),
                    "Click ramp to add",
                    muted,
                    13.,
                    Align::Right,
                );
                p.text(
                    Rect::new(32., y + 42., w, 26.),
                    "Drag keys to edit  /  Click empty space to seek",
                    muted,
                    13.,
                    Align::Left,
                );
            })
        });
    }
    fn event(&mut self, w: &Window, e: WindowEvent) {
        self.widgets.event(w, &e);
    }
    fn animating(&self) -> bool {
        self.dirty
    }
}
fn main() {
    if let Some(path) = std::env::args_os().nth(1) {
        snapshot(path, 1040, 660, 1., Study::new).unwrap()
    } else {
        window::run("Canto · Curve studio", Study::new).unwrap()
    }
}

#[test]
#[ignore = "requires a GPU"]
fn drag_adjusts_curve_and_click_adds_stop() {
    use canto_canvas::{shader::viewport, ui::Pointer};
    let (g, _) = Gpu::new(&wgpu::Instance::default(), None);
    let mut scene = Study::new(&g);
    let frame = viewport(&g, &mut scene.canvas, "out", 1040, 660).unwrap();
    scene.render(&g, &frame, 1.);
    scene.widgets.pointer(142., 407., Pointer::Down);
    scene.widgets.pointer(179., 455., Pointer::Move);
    scene.render(&g, &frame, 1.);
    scene.widgets.pointer(179., 455., Pointer::Up);
    scene.render(&g, &frame, 1.);
    let (t, value) = scene.curve.track.points().nth(1).unwrap();
    assert!((t - 0.30).abs() < 0.001 && (value - 0.5).abs() < 0.01);
    for phase in [Pointer::Down, Pointer::Up] {
        scene.widgets.pointer(630., 380., phase);
    }
    scene.render(&g, &frame, 1.);
    assert_eq!(scene.ramp.stops().len(), 5);
    assert_eq!(scene.ramp.selected(), 1);
}
