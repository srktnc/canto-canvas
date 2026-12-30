use canto_paint::{Align, Color, Paint, Rect};
use canto_primitives::Panel;

pub struct GradientEditor {
    stops: Vec<(f32, Color)>,
    selected: usize,
}
fn valid(color: Color) -> bool {
    [color.r, color.g, color.b, color.a]
        .iter()
        .all(|v| (0.0..=1.).contains(v))
}
impl GradientEditor {
    pub fn new(stops: Vec<(f32, Color)>) -> Result<Self, String> {
        if stops.len() < 2
            || stops
                .iter()
                .any(|(x, c)| !(0.0..=1.).contains(x) || !valid(*c))
            || stops.windows(2).any(|pair| pair[0].0 >= pair[1].0)
        {
            return Err("expected two or more ordered RGBA stops in [0,1]".into());
        }
        Ok(Self { stops, selected: 0 })
    }
    pub fn stops(&self) -> &[(f32, Color)] {
        &self.stops
    }
    pub fn selected(&self) -> usize {
        self.selected
    }
    pub fn insert(&mut self, at: f32) -> bool {
        if !(0.0..=1.).contains(&at) {
            return false;
        }
        let i = self.stops.partition_point(|&(x, _)| x < at);
        if self.stops.get(i).is_some_and(|s| s.0 == at) {
            self.selected = i;
            return false;
        }
        self.stops.insert(i, (at, self.sample(at)));
        self.selected = i;
        true
    }
    pub fn remove_selected(&mut self) -> bool {
        if self.stops.len() == 2 {
            return false;
        }
        self.stops.remove(self.selected);
        self.selected = self.selected.min(self.stops.len() - 1);
        true
    }
    pub fn sample(&self, at: f32) -> Color {
        let i = self.stops.partition_point(|&(x, _)| x <= at);
        if i == 0 {
            return self.stops[0].1;
        }
        let (lo, a) = self.stops[i - 1];
        let Some(&(hi, b)) = self.stops.get(i) else {
            return a;
        };
        let t = (at - lo) / (hi - lo);
        let mix = |x: f32, y: f32| x + (y - x) * t;
        Color::rgbaf(mix(a.r, b.r), mix(a.g, b.g), mix(a.b, b.b), mix(a.a, b.a))
    }
    /// The first ID is for stop handles. The other four are RGBA sliders.
    pub fn draw(&mut self, p: &mut impl Panel, ids: [u64; 5], r: Rect) -> bool {
        if r.w < 140. || r.h < 160. {
            return false;
        }
        let theme = p.theme();
        let ramp = Rect::new(r.x + 9., r.y + 5., r.w - 18., 30.);
        let id = ids[0];
        let mut changed = false;
        let at = ((p.input().pointer.0 - ramp.x) / ramp.w).clamp(0., 1.);
        if p.hit((id, 0), ramp) {
            changed = self.insert(at)
        }
        if let Some((key, i)) = p.input().drag
            && key == id
            && i > 0
            && i <= self.stops.len()
        {
            self.selected = i - 1;
            if p.input().pressed_at != p.input().pointer
                && (i == 1 || at > self.stops[i - 2].0)
                && self.stops.get(i).is_none_or(|s| at < s.0)
                && at.is_finite()
            {
                changed |= self.stops[i - 1].0 != at;
                self.stops[i - 1].0 = at;
            }
        }
        for (i, &(x, _)) in self.stops.iter().enumerate() {
            let key = (id, i + 1);
            let mark = Rect::new(ramp.x + x * ramp.w - 8., ramp.y + 24., 16., 22.);
            if p.hit(key, mark) {
                self.selected = i
            }
        }
        let mut color = self.stops[self.selected].1;
        let h = (r.h - 56.) / 4.;
        for (i, channel) in [&mut color.r, &mut color.g, &mut color.b, &mut color.a]
            .into_iter()
            .enumerate()
        {
            let y = r.y + 56. + i as f32 * h;
            p.label(Rect::new(r.x, y, 24., h), ["R", "G", "B", "A"][i]);
            changed |= p.slider(ids[i + 1], Rect::new(r.x + 26., y, r.w - 76., h), channel);
            p.text(
                Rect::new(r.x + r.w - 46., y, 42., h),
                &format!("{:.0}", *channel * 255.),
                theme.ink,
                12.,
                Align::Right,
            );
        }
        self.stops[self.selected].1 = color;
        p.fill(ramp, 5., theme.surface);
        p.canvas().rect(
            ramp,
            5.,
            &Paint::linear_gradient_stops(
                ramp.x,
                ramp.y,
                ramp.x + ramp.w,
                ramp.y,
                self.stops.iter().copied(),
            ),
        );
        for (i, &(x, ink)) in self.stops.iter().enumerate() {
            let cx = ramp.x + x * ramp.w;
            let cy = ramp.y + 36.;
            p.canvas().dot(
                cx,
                cy,
                8.,
                if self.selected == i {
                    theme.ink
                } else {
                    theme.muted
                },
            );
            p.canvas().dot(cx, cy, 6., theme.dark);
            p.canvas().dot(cx, cy, 5., ink);
        }
        changed
    }
}
#[test]
fn insertion_preserves_gradient_and_validates_channels() {
    let mut g = GradientEditor::new(vec![(0., Color::black()), (1., Color::white())]).unwrap();
    assert!(g.insert(0.25));
    assert_eq!(g.stops()[1].1.r, 0.25);
    assert_eq!(g.sample(0.5).r, 0.5);
    assert!(!g.insert(f32::NAN));
    assert!(g.remove_selected());
    assert!(!g.remove_selected());
    assert!(
        GradientEditor::new(vec![
            (0., Color::black()),
            (1., Color::rgbaf(0., 1., 0., 2.))
        ])
        .is_err()
    );
}
