use super::*;
use std::f32::consts::{FRAC_PI_2, PI, SQRT_2, TAU};

enum Kind {
    Linear(f32),
    Corner(f32, f32),
    Radial(bool),
    Conic(f32),
}
pub(super) struct Gradient {
    kind: Kind,
    center: [Length; 2],
    repeating: bool,
    stops: Vec<(Color, Option<Length>)>,
}
impl Gradient {
    pub fn parse(s: &str) -> Result<Self, String> {
        let (kind, body) = function(s)?;
        let repeating = kind.starts_with("repeating-");
        let kind = kind.strip_prefix("repeating-").unwrap_or(kind);
        let fields = list(body)?;
        let mut stops = &fields[..];
        let mut center = [Length::Fraction(0.5); 2];
        let mut first = fields[0];
        if kind != "linear-gradient" {
            let first_at = first
                .strip_prefix("at ")
                .map(|s| ("", s))
                .or_else(|| first.split_once(" at "));
            if let Some((prefix, pos)) = first_at {
                center = position(pos)?;
                first = prefix;
                stops = &fields[1..];
            }
        }
        let kind = match kind {
            "linear-gradient" => {
                let dir = match first {
                    "to left" => Kind::Linear(-FRAC_PI_2),
                    "to right" => Kind::Linear(FRAC_PI_2),
                    "to bottom" => Kind::Linear(PI),
                    "to top" => Kind::Linear(0.),
                    "to right top" | "to top right" => Kind::Corner(1., -1.),
                    "to right bottom" | "to bottom right" => Kind::Corner(1., 1.),
                    "to left bottom" | "to bottom left" => Kind::Corner(-1., 1.),
                    "to left top" | "to top left" => Kind::Corner(-1., -1.),
                    _ if first.starts_with("to ") => {
                        return Err(format!("unknown gradient direction {first}"));
                    }
                    _ => Kind::Linear(angle(first).unwrap_or(PI)),
                };
                if first.starts_with("to ") || angle(first).is_ok() {
                    stops = &fields[1..]
                }
                dir
            }
            "radial-gradient" => {
                if matches!(first, "circle" | "ellipse") {
                    stops = &fields[1..]
                } else if !first.is_empty() && stops.len() < fields.len() {
                    return Err(format!("unsupported radial gradient {first}"));
                }
                Kind::Radial(first == "circle")
            }
            "conic-gradient" => {
                let mut start = -FRAC_PI_2;
                if let Some(from) = first.strip_prefix("from ") {
                    start += angle(from)?;
                    stops = &fields[1..];
                } else if !first.is_empty() && stops.len() < fields.len() {
                    return Err(format!("unsupported conic gradient {first}"));
                }
                Kind::Conic(start)
            }
            _ => return Err(format!("unknown gradient {kind}")),
        };
        if stops.len() < 2 {
            return Err(format!("gradient needs at least two colors in {s}"));
        }
        let mut parsed = vec![];
        for field in stops {
            let items = parts(field)?;
            let Some((value, offsets)) = items.split_first() else {
                return Err("empty stop".into());
            };
            let c = color(value)?;
            if offsets.is_empty() {
                parsed.push((c, None))
            }
            if offsets.len() > 2 {
                return Err(format!("too many stop positions in {field}"));
            }
            for offset in offsets {
                let pos = if matches!(kind, Kind::Conic(_)) && !offset.ends_with('%') {
                    Length::Fraction(angle(offset)? / TAU)
                } else {
                    Length::parse(offset)?
                };
                parsed.push((c, Some(pos)));
            }
        }
        Ok(Self {
            kind,
            repeating,
            center,
            stops: parsed,
        })
    }

    fn resolve(&self, span: f32) -> Vec<(f32, Color)> {
        // CSS distributes runs of implicit offsets between their nearest known stops.
        let mut out: Vec<(f32, Color)> = Vec::with_capacity(self.stops.len());
        let mut prev = 0;
        for (i, (c, pos)) in self.stops.iter().enumerate() {
            let at = pos.map(|v| v.resolve(span.max(0.001)) / span.max(0.001));
            let mut x = at.unwrap_or(if i + 1 == self.stops.len() { 1. } else { 0. });
            if i > 0 && (at.is_some() || i + 1 == self.stops.len()) {
                let start: f32 = out[prev].0;
                x = x.max(start);
                for (j, (t, _)) in out[prev + 1..].iter_mut().enumerate() {
                    *t = start + (x - start) * (j + 1) as f32 / (i - prev) as f32
                }
                prev = i;
            }
            out.push((x, *c))
        }
        if !self.repeating {
            return out;
        }
        let last = out[out.len() - 1];
        let period = last.0 - out[0].0;
        // Bound the stop expansion for an imperceptibly small period.
        if period <= 0. || period.recip() * out.len() as f32 > 4096. {
            return vec![(0., last.1), (1., last.1)];
        }
        let mut repeat = vec![];
        let first = out[0].0.rem_euclid(period) - period;
        for i in 0..=(1. / period).ceil() as usize + 1 {
            let start = first + period * i as f32;
            for &(offset, color) in &out {
                repeat.push((start + (offset - out[0].0), color));
            }
        }
        repeat
    }

    pub fn paint(&self, r: Rect) -> Paint {
        let (x, y) = (self.center[0].resolve(r.w), self.center[1].resolve(r.h));
        let (cx, cy) = (x + r.x, y + r.y);
        let linear = |dx: f32, dy: f32| {
            let len = dx.abs() * r.w + dy.abs() * r.h;
            let (w, h) = (dx * len * 0.5, dy * len * 0.5);
            Paint::linear_gradient_stops(cx - w, cy - h, cx + w, cy + h, self.resolve(len))
        };
        match self.kind {
            Kind::Linear(a) => linear(a.sin(), -a.cos()),
            // Opposite corners on the perpendicular diagonal share the midpoint color.
            Kind::Corner(x, y) => {
                let d = r.w.hypot(r.h);
                linear(x * r.h / d, y * r.w / d)
            }
            Kind::Radial(circle) => {
                let (rx, ry) = (x.max(r.w - x), y.max(r.h - y));
                let (rx, ry) = if circle {
                    let d = rx.hypot(ry);
                    (d, d)
                } else {
                    (rx * SQRT_2, ry * SQRT_2)
                };
                Paint::elliptical_gradient_stops(cx, cy, 0., 0., rx, ry, self.resolve(rx))
            }
            Kind::Conic(a) => Paint::conic_gradient_stops_with_angle(cx, cy, a, self.resolve(1.)),
        }
    }
}
#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn stops_and_directions() {
        let g = Gradient::parse(
            "linear-gradient(to right, #ff0000 10%, #ffff00, #00ff00 50px, #00ffff)",
        )
        .unwrap();
        let out = g.resolve(100.);
        assert!((out[1].0 - 0.3).abs() < 0.0001);
        assert_eq!(out[2].0, 0.5);
        assert_eq!(out[3].0, 1.);
        let g = Gradient::parse("repeating-linear-gradient(45deg,#000000 0 5px,#ffffff 5px 10px)")
            .unwrap();
        let out = g.resolve(100.);
        assert!(out.len() >= 40 && out.last().unwrap().0 >= 1.);
    }
    #[test]
    fn parse_multiple_layers() {
        let mut d = Decoration::default();
        d.set("background","radial-gradient(circle at 20% 30%, #ffffff, #00000000), conic-gradient(from 30deg, #ff0000, #00ff00 90deg, #0000ff)").unwrap();
        assert_eq!(d.backgrounds.len(), 2);
        assert!(d.set("background", "linear-gradient(#ff0000)").is_err());
    }
}
