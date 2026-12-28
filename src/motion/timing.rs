use super::scalar;
use cssparser::{Parser, Token};

/// Preserve nested functions such as cubic-bezier(..., ...) as a single field.
pub(crate) fn list(s: &str) -> Result<Vec<Vec<&str>>, String> {
    let mut p = Parser::new(s);
    let mut items = vec![vec![]];
    while !p.is_exhausted() {
        p.skip_whitespace();
        let start = p.position();
        match p.next().map_err(|_| "expected animation component")? {
            Token::Comma => {
                items.push(vec![]);
                continue;
            }
            Token::Function(_) => {
                p.parse_nested_block::<_, _, ()>(|nested| {
                    while nested.next().is_ok() {}
                    Ok(())
                })
                .map_err(|_| "invalid function")?;
            }
            Token::Ident(_)
            | Token::Number { .. }
            | Token::Dimension { .. }
            | Token::Percentage { .. } => {}
            _ => return Err(format!("invalid component in {s}")),
        }
        items.last_mut().unwrap().push(p.slice_from(start));
    }
    if items.iter().any(Vec::is_empty) {
        return Err(format!("empty item in {s}"));
    }
    Ok(items)
}

pub(crate) fn time(value: &str) -> Result<f64, String> {
    let (s, unit) = if let Some(ms) = value.strip_suffix("ms") {
        (ms, 1000.)
    } else if value == "0" {
        ("0", 1.)
    } else {
        (value.strip_suffix('s').ok_or("expected s or ms")?, 1.)
    };
    let seconds = s
        .parse::<f64>()
        .map_err(|_| format!("invalid time {value}"))?
        / unit;
    if !seconds.is_finite() || (seconds != 0. && seconds.abs() < 1e-9) {
        return Err(format!("invalid time {value}"));
    }
    Ok(seconds)
}

#[derive(Default, Clone, Copy, PartialEq)]
pub(crate) struct Timing {
    pub seconds: f64,
    pub delay: f64,
    pub curve: Curve,
}
impl Timing {
    pub fn parse(duration: &str, easing: Option<&str>) -> Result<Self, String> {
        let seconds = time(duration)?;
        if seconds < 0. {
            return Err("negative duration".into());
        }
        Ok(Self {
            seconds,
            delay: 0.,
            curve: Curve::parse(easing.unwrap_or("ease"))?,
        })
    }
    pub fn transition(s: &str) -> Result<Self, String> {
        if s == "none" {
            return Ok(Self::default());
        }
        let fields = list(s)?;
        if fields.len() != 1 {
            return Err("expected one duration".into());
        }
        Self::fields(&fields[0])
    }
    pub fn fields(fields: &[&str]) -> Result<Self, String> {
        let [duration, rest @ ..] = fields else {
            return Err("expected duration".into());
        };
        let (mut easing, mut delay) = (None, None);
        for &field in rest {
            if let Ok(value) = time(field)
                && delay.is_none()
            {
                delay = Some(value)
            } else if easing.is_none() {
                easing = Some(field)
            } else {
                return Err(format!("unexpected timing option {field}"));
            }
        }
        let mut t = Self::parse(duration, easing)?;
        t.delay = delay.unwrap_or_default();
        Ok(t)
    }
    pub fn ease(self, x: f32) -> f32 {
        self.curve.sample(x)
    }
}

#[derive(Default, Clone, Copy, PartialEq)]
pub(crate) enum Curve {
    #[default]
    Linear,
    Bezier([f32; 4]),
    Steps {
        n: u32,
        first: bool,
        jumps: u32,
    },
    Spring {
        mass: f32,
        stiffness: f32,
        damping: f32,
        velocity: f32,
    },
}

impl Curve {
    pub fn parse(s: &str) -> Result<Self, String> {
        let args = |name: &str| s.strip_prefix(name).and_then(|s| s.strip_suffix(')'));
        Ok(match s {
            "linear" => Self::Linear,
            "ease" => Self::Bezier([0.25, 0.1, 0.25, 1.]),
            "ease-in" => Self::Bezier([0.42, 0., 1., 1.]),
            "ease-out" => Self::Bezier([0., 0., 0.58, 1.]),
            "ease-in-out" => Self::Bezier([0.42, 0., 0.58, 1.]),
            "step-start" => Self::Steps {
                n: 1,
                first: true,
                jumps: 1,
            },
            "step-end" => Self::Steps {
                n: 1,
                first: false,
                jumps: 1,
            },
            _ if let Some(values) = args("cubic-bezier(") => {
                let [a, b, c, d]: [f32; 4] = values
                    .split(',')
                    .map(scalar)
                    .collect::<Result<Vec<_>, _>>()?
                    .try_into()
                    .map_err(|_| "expected four cubic-bezier controls")?;
                if !(0. ..=1.).contains(&a) || !(0. ..=1.).contains(&c) {
                    return Err("invalid cubic-bezier x control".into());
                }
                Self::Bezier([a, b, c, d])
            }
            _ if let Some(values) = args("steps(") => {
                let (n, position) = values.split_once(',').unwrap_or((values, "end"));
                let n = n
                    .trim()
                    .parse::<u32>()
                    .ok()
                    .filter(|n| *n > 0 && *n < u32::MAX)
                    .ok_or("invalid step count")?;
                let (first, jumps) = match position.trim() {
                    "jump-start" | "start" => (true, n),
                    "jump-end" | "end" => (false, n),
                    "jump-none" if n > 1 => (false, n - 1),
                    "jump-both" => (true, n + 1),
                    _ => return Err("invalid step position".into()),
                };
                Self::Steps { n, first, jumps }
            }
            _ if let Some(values) = args("spring(") => {
                let params = values
                    .split(',')
                    .map(scalar)
                    .collect::<Result<Vec<_>, _>>()?;
                let &[mass, stiffness, damping, ref rest @ ..] = params.as_slice() else {
                    return Err("expected spring(mass, stiffness, damping[, velocity])".into());
                };
                let velocity = match rest {
                    [] => 0.,
                    [v] => *v,
                    _ => return Err("unexpected spring parameter".into()),
                };
                if mass <= 0. || stiffness <= 0. || damping < 0. {
                    return Err("invalid spring parameters".into());
                }
                Self::Spring {
                    mass,
                    stiffness,
                    damping,
                    velocity,
                }
            }
            _ => return Err(format!("unsupported easing {s}")),
        })
    }
    fn sample(self, x: f32) -> f32 {
        match self {
            Self::Linear => x,
            Self::Steps { n, first, jumps } => {
                (((x * n as f32).floor() + f32::from(first)) / jumps as f32).min(1.)
            }
            Self::Bezier([x1, y1, x2, y2]) => {
                if x == 0. || x == 1. {
                    return x;
                }
                fn cubic(t: f32, a: f32, b: f32) -> f32 {
                    let u = 1. - t;
                    3. * u * u * t * a + 3. * u * t * t * b + t * t * t
                }
                let (mut lo, mut hi) = (0., 1.);
                for _ in 0..20 {
                    let t = (lo + hi) * 0.5;
                    if cubic(t, x1, x2) < x { lo = t } else { hi = t }
                }
                cubic((lo + hi) * 0.5, y1, y2)
            }
            // Unit step response on a normalized timeline.
            Self::Spring {
                mass,
                stiffness,
                damping,
                velocity,
            } => {
                if x == 0. || x == 1. {
                    return x;
                }
                let (offset, _) = spring_step(
                    -1.,
                    velocity.into(),
                    stiffness as f64 / mass as f64,
                    damping as f64 / mass as f64,
                    x.into(),
                );
                (1. + offset) as f32
            }
        }
    }
}

/// Closed-form evolution of x'' + damping*x' + stiffness*x = 0.
/// x is the signed displacement from a fixed target, with mass divided out.
pub(crate) fn spring_step(x: f64, v: f64, stiffness: f64, damping: f64, t: f64) -> (f64, f64) {
    let d = damping * 0.5;
    let disc = d * d - stiffness;
    if disc > 0. {
        let root = disc.sqrt();
        let fast = -d - root;
        let slow = stiffness / fast;
        let a = (v - fast * x) / (2. * root) * (slow * t).exp();
        let b = (slow * x - v) / (2. * root) * (fast * t).exp();
        return (a + b, slow * a + fast * b);
    }
    let (cos, sinc) = if disc == 0. {
        (1., t)
    } else {
        let w = (-disc).sqrt();
        ((w * t).cos(), (w * t).sin() / w)
    };
    let decay = (-d * t).exp();
    (
        decay * (x * cos + (v + d * x) * sinc),
        decay * (v * cos - (stiffness * x + d * v) * sinc),
    )
}
