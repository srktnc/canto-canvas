use super::*;
use crate::choreography::Timeline;

/// Interactive scalar timeline. Set the visible rectangle in seconds and values.
pub struct CurveEditor {
    pub track: Timeline,
    pub view: Rect,
    pub time: f32,
    pub selected: Option<usize>,
    pub snap: Option<f32>,
}
impl CurveEditor {
    pub fn new(track: Timeline, view: Rect) -> Self {
        Self {
            track,
            view,
            time: view.x,
            selected: None,
            snap: None,
        }
    }
    pub fn insert(&mut self, value: f32, easing: &str) -> Result<(), String> {
        self.selected = Some(self.track.insert(self.time, value, easing)?);
        Ok(())
    }
    pub fn remove_selected(&mut self) -> bool {
        self.selected.take().is_some_and(|i| self.track.remove(i))
    }
    fn snapped(&self, t: f32) -> f32 {
        match self.snap {
            Some(s) if s.is_finite() && s > 0. => (t / s).round() * s,
            _ => t,
        }
        .clamp(self.view.x, self.view.x + self.view.w)
    }
    /// Empty space seeks. Drag a point to retime and edit its value.
    pub fn draw(&mut self, p: &mut Panel<'_>, id: u64, r: Rect) -> bool {
        let v = self.view;
        if ![v.x, v.y, v.w, v.h, v.x + v.w, v.y + v.h]
            .iter()
            .all(|x| x.is_finite())
            || v.w <= 0.
            || v.h <= 0.
            || r.w < 32.
            || r.h < 32.
        {
            return false;
        }
        let plot = r.inset(9.);
        let x = |time: f32| plot.x + plot.w * (time - v.x) / v.w;
        let y = |value: f32| plot.y + plot.h * (1. - (value - v.y) / v.h);
        let mut changed = false;
        p.hit((id, 0), r);
        let (px, py) = p.state.pointer;
        if let Some((key, part)) = p.state.drag
            && key == id
        {
            let t = self.snapped(v.x + v.w * ((px - plot.x) / plot.w).clamp(0., 1.));
            if part == 0 {
                changed = self.time != t;
                self.time = t;
            } else if part <= self.track.points().len() {
                self.selected = Some(part - 1);
                let value = v.y + v.h * (1. - (py - plot.y) / plot.h).clamp(0., 1.);
                if p.state.pressed_at != (px, py) {
                    changed = self.track.move_key(part - 1, t, value);
                }
            }
        }
        p.fill(r, 8., p.theme.surface);
        p.canvas.vg.save();
        p.canvas.vg.intersect_scissor(r.x, r.y, r.w, r.h);
        for i in 1..4 {
            p.fill(
                Rect::new(plot.x, plot.y + i as f32 * plot.h / 4., plot.w, 1.),
                0.,
                p.theme.hover,
            );
        }
        let mut path = Path::new();
        let samples = (plot.w.ceil() as usize).clamp(2, 2048);
        for i in 0..=samples {
            let t = v.x + v.w * i as f32 / samples as f32;
            let val = self.track.sample(t);
            if i == 0 {
                path.move_to(x(t), y(val))
            } else {
                path.line_to(x(t), y(val))
            }
        }
        p.canvas
            .vg
            .stroke_path(&path, &Paint::color(p.theme.accent).with_line_width(2.));
        p.fill(
            Rect::new(x(self.time) - 0.75, plot.y, 1.5, plot.h),
            0.,
            p.theme.muted,
        );
        for (i, (time, value)) in self.track.points().enumerate() {
            let (a, b) = (x(time), y(value));
            if !contains(plot.inset(-1.), (a, b)) {
                continue;
            }
            let key = (id, i + 1);
            let hit = Rect::new(a - 7., b - 7., 14., 14.);
            if p.hit(key, hit) {
                self.selected = Some(i)
            }
            let active = self.selected == Some(i) || p.hot(key, hit);
            p.canvas.dot(
                a,
                b,
                if active { 6. } else { 4. },
                if active { p.theme.ink } else { p.theme.accent },
            );
        }
        p.canvas.vg.restore();
        changed
    }
}
#[test]
fn edit_preserves_order_and_easing() {
    let mut t = Timeline::default();
    t.key(0., 0., "linear").unwrap();
    t.key(2., 1., "linear").unwrap();
    let mut e = CurveEditor::new(t, Rect::new(0., 0., 2., 1.));
    e.snap = Some(0.25);
    e.time = e.snapped(0.97);
    e.insert(0.4, "step-start").unwrap();
    assert_eq!(e.selected, Some(1));
    assert!(!e.track.move_key(1, 2., 0.7));
    assert!(e.track.move_key(1, 1.25, 0.7));
    assert_eq!(e.track.sample(1.5), 1.);
    assert!(e.track.set_easing(1, "bad").is_err());
    assert!(e.remove_selected());
    assert_eq!(e.track.sample(1.), 0.5);
}
