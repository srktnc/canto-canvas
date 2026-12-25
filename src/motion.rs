//! Paint-space transforms do not invalidate flex layout.
use crate::paint::Rect;
use femtovg::Transform2D;

#[derive(Debug, Clone, Copy, PartialEq)]
pub(crate) struct Transform {
    pub x: f32,
    pub y: f32,
    pub angle: f32,
    pub scale: f32,
}

impl Default for Transform {
    fn default() -> Self {
        Self {
            x: 0.,
            y: 0.,
            angle: 0.,
            scale: 1.,
        }
    }
}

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

impl Transform {
    pub fn parse(mut s: &str) -> Result<Self, String> {
        let mut out = Self::default();
        if s == "none" {
            return Ok(out);
        }
        if s.is_empty() {
            return Err("empty transform".into());
        }
        while !s.is_empty() {
            let (name, args) = s.split_once('(').ok_or("expected transform function")?;
            let (args, rest) = args.split_once(')').ok_or("unterminated transform")?;
            s = rest.trim_start();
            let (dx, dy) = match name {
                "translateX" => (dimension(args, "px")?, 0.),
                "translateY" => (0., dimension(args, "px")?),
                "translate" => {
                    let (x, y) = args.split_once(',').unwrap_or((args, "0"));
                    (dimension(x, "px")?, dimension(y, "px")?)
                }
                "scale" => {
                    out.scale *= scalar(args)?;
                    continue;
                }
                "rotate" => {
                    out.angle += dimension(args, "deg")?.to_radians();
                    continue;
                }
                _ => return Err(format!("unsupported transform {name}")),
            };
            // Later translations use the axes established by earlier functions.
            let (sin, cos) = out.angle.sin_cos();
            out.x += (cos * dx - sin * dy) * out.scale;
            out.y += (sin * dx + cos * dy) * out.scale;
        }
        Ok(out)
    }
    pub fn matrix(self, r: Rect) -> Transform2D {
        let (x, y) = r.center();
        let mut m = Transform2D::translation(-x, -y);
        m.scale(self.scale, self.scale);
        m.rotate(self.angle);
        m.translate(x + self.x, y + self.y);
        m
    }
}

use femtovg::Color;

#[derive(Clone, Copy, Debug, PartialEq)]
pub(crate) struct Visual {
    pub bg: Color,
    pub opacity: f32,
    pub transform: Transform,
}
impl Default for Visual {
    fn default() -> Self {
        Self {
            bg: Color::rgba(0, 0, 0, 0),
            opacity: 1.,
            transform: Transform::default(),
        }
    }
}

#[derive(Default, Clone, Copy)]
pub(crate) struct Patch {
    pub bg: Option<Color>,
    pub opacity: Option<f32>,
    pub transform: Option<Transform>,
}
impl Patch {
    pub fn apply(self, visual: &mut Visual) {
        if let Some(v) = self.bg {
            visual.bg = v
        }
        if let Some(v) = self.opacity {
            visual.opacity = v
        }
        if let Some(v) = self.transform {
            visual.transform = v
        }
    }
}

#[derive(Default, Clone, Copy)]
pub(crate) struct Timing {
    pub seconds: f64,
    curve: Option<[f32; 4]>,
}
impl Timing {
    pub fn parse(duration: &str, easing: Option<&str>) -> Result<Self, String> {
        let (value, unit) = if let Some(ms) = duration.strip_suffix("ms") {
            (ms, 1000.)
        } else if duration == "0" {
            ("0", 1.)
        } else {
            (duration.strip_suffix('s').ok_or("expected s or ms")?, 1.)
        };
        let seconds = value
            .parse::<f64>()
            .map_err(|_| format!("invalid duration {duration}"))?
            / unit;
        if !seconds.is_finite() || seconds < 0. || (seconds > 0. && seconds < 1e-9) {
            return Err(format!("invalid duration {duration}"));
        }
        let curve = match easing.unwrap_or("ease") {
            "linear" => None,
            "ease" => Some([0.25, 0.1, 0.25, 1.]),
            "ease-in" => Some([0.42, 0., 1., 1.]),
            "ease-out" => Some([0., 0., 0.58, 1.]),
            "ease-in-out" => Some([0.42, 0., 0.58, 1.]),
            name => return Err(format!("unsupported easing {name}")),
        };
        Ok(Self { seconds, curve })
    }
    pub fn ease(self, x: f32) -> f32 {
        let Some([x1, y1, x2, y2]) = self.curve else {
            return x;
        };
        if x == 0. || x == 1. {
            return x;
        }
        fn cubic(t: f32, a: f32, b: f32) -> f32 {
            let u = 1. - t;
            3. * u * u * t * a + 3. * u * t * t * b + t * t * t
        }
        // Solve the curve's x-coordinate for elapsed time before sampling y.
        let (mut lo, mut hi) = (0., 1.);
        for _ in 0..16 {
            let t = (lo + hi) * 0.5;
            if cubic(t, x1, x2) < x { lo = t } else { hi = t }
        }
        cubic((lo + hi) * 0.5, y1, y2)
    }
}

#[derive(Default)]
pub(crate) struct Transitions {
    bg: Timing,
    opacity: Timing,
    transform: Timing,
}
impl Transitions {
    pub fn parse(s: &str) -> Result<Self, String> {
        let mut spec = Self::default();
        if s == "none" {
            return Ok(spec);
        }
        for item in s.split(',') {
            let mut fields = item.split_whitespace();
            let property = fields.next().ok_or("missing transition property")?;
            let timing = Timing::parse(fields.next().ok_or("missing duration")?, fields.next())?;
            if fields.next().is_some() {
                return Err(format!("invalid transition {item}"));
            }
            match property {
                "all" => {
                    spec = Self {
                        bg: timing,
                        opacity: timing,
                        transform: timing,
                    }
                }
                "background" => spec.bg = timing,
                "opacity" => spec.opacity = timing,
                "transform" => spec.transform = timing,
                _ => return Err(format!("unsupported transition {property}")),
            }
        }
        Ok(spec)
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
impl Mix for Transform {
    fn mix(self, b: Self, t: f32) -> Self {
        Self {
            x: self.x.mix(b.x, t),
            y: self.y.mix(b.y, t),
            angle: self.angle.mix(b.angle, t),
            scale: self.scale.mix(b.scale, t),
        }
    }
}
impl Mix for Color {
    fn mix(self, b: Self, t: f32) -> Self {
        let a = self.a.mix(b.a, t);
        if a <= 0. {
            return Color::rgba(0, 0, 0, 0);
        }
        let channel = |x: f32, y: f32| (x * self.a).mix(y * b.a, t) / a;
        Color::rgbaf(
            channel(self.r, b.r),
            channel(self.g, b.g),
            channel(self.b, b.b),
            a,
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
        let elapsed = (now - self.start).max(0.);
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
        *running |= value != to;
        value
    }
}

pub(crate) struct Motion {
    bg: Tween<Color>,
    opacity: Tween<f32>,
    transform: Tween<Transform>,
}
impl Motion {
    pub fn new(v: Visual) -> Self {
        Self {
            bg: Tween::new(v.bg),
            opacity: Tween::new(v.opacity),
            transform: Tween::new(v.transform),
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
            bg: self.bg.update(v.bg, now, spec.bg, running),
            opacity: self.opacity.update(v.opacity, now, spec.opacity, running),
            transform: self
                .transform
                .update(v.transform, now, spec.transform, running),
        }
    }
}
