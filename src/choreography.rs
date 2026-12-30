//! Time-based motion tools for custom canvas elements.
//! All public clocks, including pointer samples, are measured in seconds.
use crate::{
    motion::{Mix, Timing, spring_step},
    paint::{Path, Rect},
};
use kurbo::{BezPath, PathEl, Point};

/// Evaluate a CSS cubic Bézier on the unit interval without parsing CSS or
/// allocating a timeline. Y controls may overshoot. X controls must be in `[0,1]`.
pub fn cubic_bezier(controls: [f32; 4], progress: f32) -> Option<f32> {
    if !controls.iter().all(|c| c.is_finite())
        || !(0. ..=1.).contains(&controls[0])
        || !(0. ..=1.).contains(&controls[2])
        || !progress.is_finite()
    {
        return None;
    }
    Some(
        Timing {
            curve: crate::motion::Curve::Bezier(controls),
            ..Default::default()
        }
        .ease(progress.clamp(0., 1.)),
    )
}

/// Scalar keyframes with an independent easing curve for each segment.
#[derive(Default, Clone)]
pub struct Timeline(Vec<(f32, f32, Timing)>);
impl Timeline {
    /// The easing controls motion from this key to the next key.
    pub fn key(&mut self, seconds: f32, value: f32, easing: &str) -> Result<(), String> {
        if !seconds.is_finite()
            || !value.is_finite()
            || self.0.last().is_some_and(|k| k.0 >= seconds)
        {
            return Err("timeline keys need increasing finite times and finite values".into());
        }
        self.0
            .push((seconds, value, Timing::parse("1s", Some(easing))?));
        Ok(())
    }
    pub fn points(&self) -> impl ExactSizeIterator<Item = (f32, f32)> + '_ {
        self.0.iter().map(|k| (k.0, k.1))
    }
    pub fn insert(&mut self, time: f32, value: f32, easing: &str) -> Result<usize, String> {
        if !time.is_finite() || !value.is_finite() {
            return Err("invalid key".into());
        }
        let i = self.0.partition_point(|k| k.0 < time);
        if self.0.get(i).is_some_and(|k| k.0 == time) {
            return Err("duplicate key time".into());
        }
        let curve = Timing::parse("1s", Some(easing))?;
        self.0.insert(i, (time, value, curve));
        Ok(i)
    }
    pub fn set_easing(&mut self, i: usize, easing: &str) -> Result<(), String> {
        let k = self.0.get_mut(i).ok_or("unknown key")?;
        k.2 = Timing::parse("1s", Some(easing))?;
        Ok(())
    }
    /// Preserve key order and outgoing easing. Invalid moves leave the track untouched.
    pub fn move_key(&mut self, i: usize, time: f32, value: f32) -> bool {
        if i >= self.0.len()
            || !time.is_finite()
            || !value.is_finite()
            || i > 0 && self.0[i - 1].0 >= time
            || self.0.get(i + 1).is_some_and(|k| k.0 <= time)
        {
            return false;
        }
        let key = &mut self.0[i];
        if (key.0, key.1) == (time, value) {
            return false;
        }
        key.0 = time;
        key.1 = value;
        true
    }
    pub fn remove(&mut self, i: usize) -> bool {
        if i >= self.0.len() {
            return false;
        }
        self.0.remove(i);
        true
    }
    pub fn sample(&self, seconds: f32) -> f32 {
        let index = self.0.partition_point(|key| key.0 <= seconds);
        if index == 0 {
            return self.0.first().map_or(0., |k| k.1);
        }
        let (start, a, ease) = self.0[index - 1];
        let Some(&(end, b, _)) = self.0.get(index) else {
            return a;
        };
        a.mix(b, ease.ease((seconds - start) / (end - start)))
    }
    /// Repeat over the first-to-last key interval. Alternate reverses each
    /// second pass. Negative times wrap in the same coordinate system.
    pub fn repeat(&self, seconds: f32, alternate: bool) -> f32 {
        let (Some(first), Some(last)) = (self.0.first(), self.0.last()) else {
            return 0.;
        };
        let duration = last.0 as f64 - first.0 as f64;
        if duration == 0. || !seconds.is_finite() {
            return first.1;
        }
        let phase = (seconds as f64 - first.0 as f64).rem_euclid(if alternate {
            2. * duration
        } else {
            duration
        });
        let offset = if phase > duration {
            2. * duration - phase
        } else {
            phase
        };
        self.sample((first.0 as f64 + offset) as f32)
    }

    /// Crossfade between two tracks sampled on the same clock.
    pub fn blend(&self, other: &Self, seconds: f32, weight: f32) -> f32 {
        self.sample(seconds)
            .mix(other.sample(seconds), weight.clamp(0., 1.))
    }

    pub fn stagger(&self, seconds: f32, index: usize, delay: f32) -> f32 {
        self.sample(seconds - delay * index as f32)
    }
    /// Interpolate shared element bounds in the same logical coordinate system.
    pub fn shared_bounds(&self, seconds: f32, from: Rect, to: Rect) -> Rect {
        let t = self.sample(seconds);
        Rect::new(
            from.x.mix(to.x, t),
            from.y.mix(to.y, t),
            from.w.mix(to.w, t).max(0.),
            from.h.mix(to.h, t).max(0.),
        )
    }
}

/// A draggable point with velocity continuity across release. An absent target
/// lets it coast under friction. A target attracts it with a damped spring.
pub struct DragSpring {
    position: [f32; 2],
    velocity: [f32; 2],
    last: Option<f32>,
    stiffness: f32,
    damping: f32,
}
impl DragSpring {
    pub fn new(position: [f32; 2], stiffness: f32, damping: f32) -> Result<Self, String> {
        if !position.into_iter().all(f32::is_finite)
            || !stiffness.is_finite()
            || !damping.is_finite()
            || stiffness <= 0.
            || damping <= 0.
        {
            return Err("expected positive finite spring parameters".into());
        }
        Ok(Self {
            position,
            velocity: [0.; 2],
            last: None,
            stiffness,
            damping,
        })
    }
    pub fn position(&self) -> [f32; 2] {
        self.position
    }
    /// Current velocity in logical units per second.
    pub fn velocity(&self) -> [f32; 2] {
        self.velocity
    }
    pub fn drag(&mut self, p: [f32; 2], time: f32) {
        if !p.into_iter().all(f32::is_finite) || !time.is_finite() {
            return;
        }
        if let Some(last) = self.last {
            let dt = (time - last).max(1. / 240.);
            for (i, v) in self.velocity.iter_mut().enumerate() {
                *v = (*v).mix((p[i] - self.position[i]) / dt, 0.45)
            }
        } else {
            self.velocity = [0.; 2]
        }
        self.last = Some(time);
        self.position = p;
    }
    pub fn release(&mut self) {
        self.last = None
    }
    /// Coast with friction inside the supplied limits. Beyond either edge
    /// use the existing damped spring to return, retaining release velocity.
    /// True requests another animation frame. Active drags are event driven.
    pub fn advance_bounded(
        &mut self,
        dt: f32,
        min: [f32; 2],
        max: [f32; 2],
    ) -> Result<bool, String> {
        if !dt.is_finite()
            || dt < 0.
            || (0..2).any(|i| !min[i].is_finite() || !max[i].is_finite() || min[i] > max[i])
        {
            return Err("expected finite ordered drag bounds and a nonnegative timestep".into());
        }
        if self.last.is_some() {
            return Ok(false);
        }
        let mut moving = false;
        for i in 0..2 {
            let (x, v) = (self.position[i] as f64, self.velocity[i] as f64);
            let (lo, hi) = (min[i] as f64, max[i] as f64);
            let damping = self.damping as f64;
            let dt = dt as f64;
            let edge = if x < lo || (x == lo && v < 0.) {
                Some(lo)
            } else if x > hi || (x == hi && v > 0.) {
                Some(hi)
            } else {
                None
            };
            let exponent = -damping * dt;
            let free = x - v * exponent.exp_m1() / damping;
            let (position, speed) = if let Some(goal) =
                edge.or_else(|| (free < lo || free > hi).then(|| free.clamp(lo, hi)))
            {
                // Integrate the friction segment up to first contact exactly.
                let hit = if edge.is_some() {
                    0.
                } else {
                    (-(-damping * (goal - x) / v).ln_1p() / damping).clamp(0., dt)
                };
                let (offset, speed) = spring_step(
                    if edge.is_some() { x - goal } else { 0. },
                    v * (-damping * hit).exp(),
                    self.stiffness as f64,
                    damping,
                    dt - hit,
                );
                (goal + offset, speed)
            } else {
                (free, v * exponent.exp())
            };
            let rest = position.clamp(lo, hi);
            if (rest - position).abs() < 0.01 && speed.abs() < 0.05 {
                self.position[i] = rest as f32;
                self.velocity[i] = 0.;
            } else {
                self.position[i] = position as f32;
                self.velocity[i] = speed as f32;
                moving = true;
            }
        }
        Ok(moving)
    }
    /// Interrupt a drag or kinetic motion without carrying its velocity forward.
    pub fn stop(&mut self) {
        self.last = None;
        self.velocity = [0.; 2];
    }
    pub fn advance(&mut self, dt: f32, target: Option<[f32; 2]>) {
        if self.last.is_some() || dt <= 0. || !dt.is_finite() {
            return;
        }
        if target.is_some_and(|point| point.iter().any(|n| !n.is_finite())) {
            return;
        }
        let dt = dt as f64;
        let damping = self.damping as f64;
        for axis in 0..2 {
            let x = self.position[axis] as f64;
            let v = self.velocity[axis] as f64;
            let (next, velocity) = if let Some(point) = target {
                let goal = point[axis] as f64;
                let (offset, velocity) =
                    spring_step(x - goal, v, self.stiffness as f64, damping, dt);
                (goal + offset, velocity)
            } else {
                let exponent = -damping * dt;
                (x - v * exponent.exp_m1() / damping, v * exponent.exp())
            };
            self.position[axis] = next as f32;
            self.velocity[axis] = velocity as f32;
        }
    }
}

/// Morph corresponding control points. Both SVG paths must have the same
/// command sequence after SVG parsing, including subpath boundaries.
pub struct Morph {
    from: BezPath,
    to: BezPath,
}
impl Morph {
    pub fn new(from: &str, to: &str) -> Result<Self, String> {
        let parse = |s| BezPath::from_svg(s).map_err(|_| "invalid SVG shape");
        let (from, to) = (parse(from)?, parse(to)?);
        if from.elements().is_empty()
            || from.elements().len() != to.elements().len()
            || from
                .elements()
                .iter()
                .zip(to.elements())
                .any(|(a, b)| std::mem::discriminant(a) != std::mem::discriminant(b))
        {
            return Err("SVG shapes need matching path commands".into());
        }
        Ok(Self { from, to })
    }
    pub fn sample(&self, t: f32) -> Path {
        let mut path = Path::new();
        let point = |a: &Point, b: &Point| {
            (
                (a.x as f32).mix(b.x as f32, t),
                (a.y as f32).mix(b.y as f32, t),
            )
        };
        use PathEl::*;
        for pair in self.from.elements().iter().zip(self.to.elements()) {
            match pair {
                (MoveTo(a), MoveTo(b)) => {
                    let (x, y) = point(a, b);
                    path.move_to(x, y)
                }
                (LineTo(a), LineTo(b)) => {
                    let (x, y) = point(a, b);
                    path.line_to(x, y)
                }
                (QuadTo(a, c), QuadTo(b, d)) => {
                    let (x, y) = point(a, b);
                    let (u, v) = point(c, d);
                    path.quad_to(x, y, u, v)
                }
                (CurveTo(a, c, e), CurveTo(b, d, f)) => {
                    let (x, y) = point(a, b);
                    let (u, v) = point(c, d);
                    let (q, r) = point(e, f);
                    path.bezier_to(x, y, u, v, q, r)
                }
                (ClosePath, ClosePath) => path.close(),
                _ => unreachable!("mismatched path validated at construction"),
            }
        }
        path
    }
}

mod lottie;
pub use lottie::{LottieTransform, Pose};

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn shared_timing_drag_and_coast() {
        let mut track = Timeline::default();
        track.key(0., 0., "linear").unwrap();
        track.key(1., 1., "linear").unwrap();
        assert_eq!(track.stagger(0.75, 2, 0.25), 0.25);
        assert_eq!(
            track
                .shared_bounds(0.5, Rect::default(), Rect::new(0., 0., 10., 40.))
                .h,
            20.
        );
        assert!(track.key(1., 3., "linear").is_err());
        let mut p = DragSpring::new([0., 0.], 80., 15.).unwrap();
        p.drag([0., 0.], 0.);
        p.drag([10., 0.], 0.1);
        p.release();
        p.advance(0.2, None);
        assert!(p.position()[0] > 10.);
        p.advance(3., Some([0., 0.]));
        assert!(p.position()[0].abs() < 0.01);
    }
    #[test]
    fn release_is_independent_of_frame_pacing() {
        for damping in [5., 20., 50.] {
            for goal in [None, Some([18., -9.])] {
                let simulate = |frames| {
                    let mut p = DragSpring::new([0.; 2], 100., damping).unwrap();
                    p.drag([0.; 2], 0.);
                    p.drag([4., 8.], 0.1);
                    p.release();
                    for _ in 0..frames {
                        p.advance(0.5 / frames as f32, goal);
                    }
                    [p.position(), p.velocity()]
                };
                let once = simulate(1);
                for frames in [15, 30, 60] {
                    for (a, b) in once
                        .into_iter()
                        .flatten()
                        .zip(simulate(frames).into_iter().flatten())
                    {
                        assert!((a - b).abs() < 0.0002, "{a} vs {b}");
                    }
                }
            }
        }
    }

    #[test]
    fn repeat_blend_and_initial_spring_velocity() {
        let mut track = Timeline::default();
        track.key(1., 0., "linear").unwrap();
        track.key(3., 10., "linear").unwrap();
        assert_eq!(track.repeat(0., false), 5.);
        assert_eq!(track.repeat(3., true), 10.);
        assert_eq!(track.repeat(4.5, true), 2.5);
        assert_eq!(track.repeat(4.5, false), 7.5);
        let mut spring = Timeline::default();
        spring.key(0., 0., "spring(1, 100, 20, 10)").unwrap();
        spring.key(1., 1., "linear").unwrap();
        assert!((spring.sample(0.1) - (1. - (-1f32).exp())).abs() < 1e-6);
        assert_eq!(track.blend(&spring, 2., 0.25), 4.);
        assert!(spring.key(2., 1., "spring(1,2,3,4,5)").is_err());
    }
    #[test]
    fn svg_shape_validation() {
        assert!(Morph::new("M0 0L20 0Z", "M0 0Q0 10 20 0Z").is_err());
        Morph::new("M0 0L2 0Z", "M0 0L5 0Z").unwrap().sample(0.5);
    }
}

#[test]
fn spring_handles_bounds_fling_and_interruption() {
    let mut spring = DragSpring::new([0., 0.], 100., 20.).unwrap();
    spring.drag([0., 0.], 0.);
    spring.drag([9., 2.], 0.01);
    assert!(!spring.advance_bounded(0.1, [0.; 2], [10.; 2]).unwrap());
    spring.release();
    assert!(spring.advance_bounded(0.05, [0.; 2], [10.; 2]).unwrap());
    assert!(spring.position()[0] > 10.);
    assert!(spring.position()[1] > 2. && spring.position()[1] < 10.);
    assert!(!spring.advance_bounded(3., [0.; 2], [10.; 2]).unwrap());
    assert_eq!(spring.position()[0], 10.);
    spring.drag([2., 4.], 2.);
    spring.stop();
    assert_eq!(spring.velocity(), [0.; 2]);
    assert!(spring.advance_bounded(1., [10.; 2], [0.; 2]).is_err());
}
