//! Time-based motion tools for custom canvas elements.
//! All public clocks, including pointer samples, are measured in seconds.
use crate::{
    motion::{Mix, Timing},
    paint::{Path, Rect},
};
use kurbo::{BezPath, PathEl, Point};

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
    pub fn advance(&mut self, dt: f32, target: Option<[f32; 2]>) {
        if self.last.is_some() || dt <= 0. || !dt.is_finite() {
            return;
        }
        // Bounded substeps and implicit integration keep stiff springs stable.
        let n = (dt * 120.).ceil().clamp(1., 120.) as usize;
        let h = dt / n as f32;
        for _ in 0..n {
            for (axis, v) in self.velocity.iter_mut().enumerate() {
                let p = &mut self.position[axis];
                if let Some(t) = target {
                    *v = (*v + h * self.stiffness * (t[axis] - *p))
                        / (1. + h * self.damping + h * h * self.stiffness);
                    *p += h * *v;
                } else {
                    let decay = (-self.damping * h).exp();
                    *p += *v * (1. - decay) / self.damping;
                    *v *= decay;
                }
            }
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
    fn svg_shape_validation() {
        assert!(Morph::new("M0 0L20 0Z", "M0 0Q0 10 20 0Z").is_err());
        Morph::new("M0 0L2 0Z", "M0 0L5 0Z").unwrap().sample(0.5);
    }
}
