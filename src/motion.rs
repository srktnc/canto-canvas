//! Paint-space transforms do not invalidate flex layout.
use crate::paint::Rect;
use femtovg::Transform2D;

mod path;
mod transform;
pub(crate) use path::{Distance, MotionPath, distance};
pub(crate) use transform::{Origin, Transform};
pub(crate) fn scalar(s: &str) -> Result<f32, String> {
    s.trim()
        .parse::<f32>()
        .ok()
        .filter(|n| n.is_finite())
        .ok_or_else(|| format!("invalid number {s}"))
}

fn dimension(s: &str, unit: &str) -> Result<f32, String> {
    let s = s.trim();
    if s == "0" {
        return Ok(0.);
    }
    scalar(
        s.strip_suffix(unit)
            .ok_or_else(|| format!("expected {unit} in {s}"))?,
    )
}

use femtovg::Color;

#[derive(Clone, Copy, Debug, PartialEq)]
pub(crate) struct Visual {
    pub bg: Color,
    pub opacity: f32,
    pub transform: Transform,
    pub origin: Origin,
    pub distance: Distance,
    layout: Transform2D,
}
impl Visual {
    pub(crate) fn same_geometry(&self, other: &Self) -> bool {
        self.transform == other.transform
            && self.origin == other.origin
            && self.layout == other.layout
    }

    pub fn matrix(self, r: Rect) -> Transform2D {
        self.transform.around(r, self.origin) * self.layout
    }
}
impl Default for Visual {
    fn default() -> Self {
        Self {
            bg: Color::rgba(0, 0, 0, 0),
            opacity: 1.,
            transform: Transform::default(),
            origin: Origin::default(),
            distance: Distance::default(),
            layout: Transform2D::identity(),
        }
    }
}

#[derive(Default, Clone, Copy, PartialEq)]
pub(crate) struct Patch {
    pub bg: Option<Color>,
    pub opacity: Option<f32>,
    pub transform: Option<Transform>,
    pub distance: Option<Distance>,
}
impl Patch {
    pub fn apply(self, visual: &mut Visual) {
        if let Some(v) = self.bg {
            visual.bg = v
        }
        if let Some(v) = self.opacity {
            visual.opacity = v
        }
        if let Some(v) = self.distance {
            visual.distance = v
        }
        if let Some(v) = self.transform {
            visual.transform = v
        }
    }
}

mod timing;
pub(crate) use timing::{Curve, Timing, list, spring_step, time};
#[derive(Default)]
pub(crate) struct Transitions {
    bg: Timing,
    opacity: Timing,
    transform: Timing,
    distance: Timing,
}
impl Transitions {
    pub fn changes_transform(&self) -> bool {
        self.transform.seconds != 0. || self.transform.delay != 0.
    }
    pub fn immediate(&self) -> bool {
        [self.bg, self.opacity, self.transform, self.distance]
            .iter()
            .all(|t| t.seconds == 0. && t.delay == 0.)
    }

    pub fn parse(s: &str) -> Result<Self, String> {
        let mut spec = Self::default();
        if s == "none" {
            return Ok(spec);
        }
        for item in list(s)? {
            let property = item[0];
            let timing = Timing::fields(&item[1..])?;
            spec.set(property, timing)?;
        }
        Ok(spec)
    }
    pub fn set(&mut self, property: &str, timing: Timing) -> Result<(), String> {
        match property {
            "all" => {
                *self = Self {
                    bg: timing,
                    opacity: timing,
                    transform: timing,
                    distance: timing,
                }
            }
            "background" | "background-color" => self.bg = timing,
            "opacity" => self.opacity = timing,
            "transform" => self.transform = timing,
            "offset-distance" => self.distance = timing,
            _ => return Err(format!("unsupported transition {property}")),
        }
        Ok(())
    }
}

pub(crate) trait Mix: Copy + PartialEq {
    fn mix(self, b: Self, t: f32) -> Self;
}
impl Mix for f32 {
    fn mix(self, b: Self, t: f32) -> Self {
        self + (b - self) * t
    }
}
impl Mix for [f32; 4] {
    fn mix(self, b: Self, t: f32) -> Self {
        std::array::from_fn(|i| self[i].mix(b[i], t))
    }
}
impl Mix for Color {
    fn mix(self, b: Self, t: f32) -> Self {
        let a = self.a.mix(b.a, t);
        if a <= 0. {
            return Color::rgba(0, 0, 0, 0);
        }
        let channel = |x: f32, y: f32| ((x * self.a).mix(y * b.a, t) / a).clamp(0., 1.);
        Color::rgbaf(
            channel(self.r, b.r),
            channel(self.g, b.g),
            channel(self.b, b.b),
            a.min(1.),
        )
    }
}
struct Tween<T> {
    from: T,
    to: T,
    start: f64,
}
impl<T: Mix> Tween<T> {
    fn new(v: T) -> Self {
        Self {
            from: v,
            to: v,
            start: 0.,
        }
    }
    fn sample(&self, now: f64, timing: Timing) -> T {
        let elapsed = now - self.start - timing.delay;
        if elapsed < 0. {
            return self.from;
        }
        if self.from == self.to || elapsed >= timing.seconds {
            return self.to;
        }
        self.from
            .mix(self.to, timing.ease((elapsed / timing.seconds) as f32))
    }
    fn update(&mut self, to: T, now: f64, timing: Timing, running: &mut bool) -> T {
        if self.to != to {
            self.from = self.sample(now, timing);
            self.to = to;
            self.start = now;
        }
        let value = self.sample(now, timing);
        *running |= self.from != self.to && now < self.start + timing.delay + timing.seconds;
        value
    }
}

pub(crate) struct Motion {
    bg: Tween<Color>,
    opacity: Tween<f32>,
    transform: Tween<Transform>,
    distance: Tween<Distance>,
}
impl Motion {
    pub fn new(v: Visual) -> Self {
        Self {
            bg: Tween::new(v.bg),
            opacity: Tween::new(v.opacity),
            transform: Tween::new(v.transform),
            distance: Tween::new(v.distance),
        }
    }
    pub fn update(
        &mut self,
        v: Visual,
        spec: &Transitions,
        now: f64,
        running: &mut bool,
    ) -> Visual {
        Visual {
            origin: v.origin,
            distance: self
                .distance
                .update(v.distance, now, spec.distance, running),
            layout: Transform2D::identity(),
            bg: self.bg.update(v.bg, now, spec.bg, running),
            opacity: self
                .opacity
                .update(v.opacity, now, spec.opacity, running)
                .clamp(0., 1.),
            transform: self
                .transform
                .update(v.transform, now, spec.transform, running),
        }
    }
}

/// Animate a reflow in paint space. Never feed intermediate geometry to Taffy.
#[derive(Default)]
pub(crate) struct LayoutMotion(Option<Tween<[f32; 4]>>);
impl LayoutMotion {
    pub fn from_rect(r: Rect) -> Self {
        Self(Some(Tween::new([r.x, r.y, r.w, r.h])))
    }
    pub fn apply(&mut self, r: Rect, timing: Timing, now: f64, v: &mut Visual, running: &mut bool) {
        if timing.seconds == 0. || r.w <= 0. || r.h <= 0. {
            self.0 = None;
            return;
        }
        let target = [r.x, r.y, r.w, r.h];
        let tween = self.0.get_or_insert_with(|| Tween::new(target));
        let [x, y, w, h] = tween.update(target, now, timing, running);
        let mut m = Transform2D::translation(-r.x, -r.y);
        m.scale(w / r.w, h / r.h);
        m.translate(x, y);
        v.layout = m;
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn nested_functions_keep_their_commas_and_delays() {
        let spec=Transitions::parse("transform 1s cubic-bezier(.25, .25, .75, .75) -0.5s, opacity 400ms 100ms steps(4, end)").unwrap();
        let mut m = Motion::new(Visual::default());
        let mut target = Visual {
            opacity: 0.,
            ..Visual::default()
        };
        target.transform.x = 100.;
        let mut running = false;
        let v = m.update(target, &spec, 0., &mut running);
        assert!(running && (v.transform.x - 50.).abs() < 0.001);
        assert_eq!(v.opacity, 1.);
        assert_eq!(m.update(target, &spec, 0.225, &mut running).opacity, 0.75);
        running = false;
        assert_eq!(m.update(target, &spec, 0.6, &mut running).opacity, 0.);
        assert!(!running);
    }
    #[test]
    fn layout_motion_interpolates_position_and_size() {
        let mut v = Visual::default();
        let mut m = LayoutMotion::default();
        let a = Rect::new(0., 0., 100., 40.);
        let b = Rect::new(60., 20., 200., 40.);
        let t = Timing::transition("1s linear").unwrap();
        let mut running = false;
        m.apply(a, t, 0., &mut v, &mut running);
        m.apply(b, t, 1., &mut v, &mut running);
        m.apply(b, t, 1.5, &mut v, &mut running);
        assert_eq!(v.matrix(b).transform_point(260., 60.), (180., 50.));
        assert!(running);
    }
    #[test]
    fn step_modes_and_springs() {
        assert_eq!(
            Timing::transition("1s steps(2, start)").unwrap().ease(0.),
            0.5
        );
        assert_eq!(
            Timing::transition("1s steps(2, jump-none)")
                .unwrap()
                .ease(0.5),
            1.
        );
        let bounce = Timing::transition("1s spring(1, 180, 10)").unwrap();
        assert!(bounce.ease(0.25) > 1.);
        for s in [
            "1s steps(0)",
            "1s steps(1,jump-none)",
            "1s cubic-bezier(1.2,0,0,1)",
            "1s spring(0,20,3)",
        ] {
            assert!(Timing::transition(s).is_err())
        }
    }
}
