//! SVG motion paths are measured once when styles resolve, in logical pixels.
use super::{Mix, Visual, dimension, scalar};

#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub(crate) struct Distance {
    pixels: f32,
    fraction: f32,
}
impl Mix for Distance {
    fn mix(self, b: Self, t: f32) -> Self {
        Self {
            pixels: self.pixels.mix(b.pixels, t),
            fraction: self.fraction.mix(b.fraction, t),
        }
    }
}
pub(crate) fn distance(s: &str) -> Result<Distance, String> {
    if let Some(percent) = s.strip_suffix('%') {
        Ok(Distance {
            pixels: 0.,
            fraction: scalar(percent)? / 100.,
        })
    } else {
        Ok(Distance {
            pixels: dimension(s, "px")?,
            fraction: 0.,
        })
    }
}

use kurbo::{BezPath, MeasuredCurve};
#[derive(Default)]
pub(crate) struct MotionPath {
    curve: Option<Box<MeasuredCurve>>,
    fixed: bool,
    angle: f32,
    origin: [f32; 2],
    pub anchor: Option<super::Origin>,
}
impl MotionPath {
    pub fn is_empty(&self) -> bool {
        self.curve.is_none()
    }
    pub fn parse(s: &str) -> Result<Self, String> {
        if s == "none" {
            return Ok(Self::default());
        }
        let data = s
            .strip_prefix("path(")
            .and_then(|s| s.strip_suffix(')'))
            .ok_or("expected path()")?
            .trim();
        let path = data
            .strip_prefix('"')
            .and_then(|s| s.strip_suffix('"'))
            .or_else(|| data.strip_prefix("'").and_then(|s| s.strip_suffix("'")))
            .ok_or("expected a quoted SVG path")?;
        let path = BezPath::from_svg(path).map_err(|_| "invalid SVG path")?;
        let mut curves = MeasuredCurve::from_path(&path, 0.05);
        let curve = curves.next().ok_or("empty motion path")?;
        if curves.next().is_some() {
            return Err("motion path needs one continuous subpath".into());
        }
        Ok(Self {
            curve: Some(Box::new(curve)),
            ..Default::default()
        })
    }
    pub fn offset(v: &str) -> Result<(Self, Distance), String> {
        if v == "none" {
            return Ok((Self::default(), Distance::default()));
        }
        let fields = super::list(v)?;
        let [group] = fields.as_slice() else {
            return Err("one offset path required".into());
        };
        let [curve, rest @ ..] = group.as_slice() else {
            return Err("missing offset path".into());
        };
        let mut path = Self::parse(curve)?;
        let (d, rotate) = match rest {
            [value, rest @ ..]
                if value.ends_with("px") || value.ends_with('%') || *value == "0" =>
            {
                (distance(value)?, rest)
            }
            _ => (Distance::default(), rest),
        };
        if !rotate.is_empty() {
            path.set_rotate(&rotate.join(" "))?
        }
        Ok((path, d))
    }
    pub fn set_position(&mut self, v: &str) -> Result<(), String> {
        if matches!(v, "auto" | "normal") {
            self.origin = [0.; 2];
            return Ok(());
        }
        let fields = v.split_whitespace().collect::<Vec<_>>();
        let [x, y] = fields.as_slice() else {
            return Err("offset-position needs two pixel lengths".into());
        };
        self.origin = [dimension(x, "px")?, dimension(y, "px")?];
        Ok(())
    }
    pub fn set_rotate(&mut self, v: &str) -> Result<(), String> {
        let fields = v.split_whitespace().collect::<Vec<_>>();
        let (fixed, bias, angle) = match fields.as_slice() {
            ["auto"] => (false, 0., "0"),
            ["reverse"] => (false, std::f32::consts::PI, "0"),
            ["auto", a] => (false, 0., *a),
            ["reverse", a] => (false, std::f32::consts::PI, *a),
            [a] => (true, 0., *a),
            _ => return Err("invalid offset-rotate".into()),
        };
        self.fixed = fixed;
        self.angle = bias + super::transform::angle(angle)?;
        Ok(())
    }
    pub fn apply(&self, v: &mut Visual) {
        let Some(path) = self.curve.as_ref() else {
            return;
        };
        let mut s = f64::from(v.distance.pixels) + f64::from(v.distance.fraction) * path.length();
        if !path.is_closed() {
            s = s.clamp(0., path.length())
        }
        let frame = path.frame(s);
        if let Some(anchor) = self.anchor {
            v.origin = anchor;
            v.transform.offset_anchor(anchor);
        }
        v.transform.x += self.origin[0] + frame.point.x as f32;
        v.transform.y += self.origin[1] + frame.point.y as f32;
        v.transform.angle += self.angle;
        if !self.fixed {
            v.transform.angle += frame.tangent.y.atan2(frame.tangent.x) as f32;
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn shorthand_and_local_start_offset() {
        let (mut p, d) = MotionPath::offset(r#"path("M0 0 L0 100") 30% reverse 15deg"#).unwrap();
        p.set_position("12px -5px").unwrap();
        let mut v = Visual {
            distance: d,
            ..Default::default()
        };
        p.apply(&mut v);
        assert_eq!(v.transform.x, 12.);
        assert!((v.transform.y - 25.).abs() < 0.001);
        assert!((v.transform.angle.to_degrees() - 285.).abs() < 0.001);
    }
    #[test]
    fn arc_length_interpolation() {
        let p = MotionPath::parse(r#"path("M0 0 L40 0 L40 60")"#).unwrap();
        let mut v = Visual {
            distance: distance("20px")
                .unwrap()
                .mix(distance("100%").unwrap(), 0.5),
            ..Visual::default()
        };
        p.apply(&mut v);
        assert!((v.transform.x - 40.).abs() < 0.01);
        assert!((v.transform.y - 20.).abs() < 0.01);
        assert!((v.transform.angle - std::f32::consts::FRAC_PI_2).abs() < 0.01);
        assert!(MotionPath::parse("path('M0 0L0 0')").is_err());
    }
}
