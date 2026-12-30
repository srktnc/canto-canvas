use super::{Mix, dimension, scalar};
use crate::paint::Rect;
use femtovg::Transform2D;
use std::f32::consts::TAU;

#[derive(Debug, Clone, Copy, PartialEq)]
enum Axis {
    Fraction(f32),
    Px(f32),
}
impl Axis {
    fn parse(s: &str) -> Result<Self, String> {
        match s.trim().strip_suffix('%') {
            Some(v) => Ok(Self::Fraction(scalar(v)? * 0.01)),
            None => Ok(Self::Px(dimension(s, "px")?)),
        }
    }
    fn resolve(self, size: f32) -> f32 {
        match self {
            Self::Fraction(v) => v * size,
            Self::Px(v) => v,
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq)]
pub(crate) struct Origin(Axis, Axis);
impl Default for Origin {
    fn default() -> Self {
        Self(Axis::Fraction(0.5), Axis::Fraction(0.5))
    }
}
impl Origin {
    pub fn point(self, r: Rect) -> (f32, f32) {
        (r.x + self.0.resolve(r.w), r.y + self.1.resolve(r.h))
    }
    pub fn parse(s: &str) -> Result<Self, String> {
        let words = s.split_whitespace().collect::<Vec<_>>();
        let (x, y) = match words.as_slice() {
            [v] if matches!(*v, "top" | "bottom") => ("center", *v),
            [v] => (*v, "center"),
            [a, b] if matches!(*a, "top" | "bottom") || matches!(*b, "left" | "right") => (*b, *a),
            [a, b] => (*a, *b),
            _ => return Err(format!("invalid transform-origin {s}")),
        };
        let x = match x {
            "left" => Axis::Fraction(0.),
            "right" => Axis::Fraction(1.),
            "center" => Axis::Fraction(0.5),
            v => Axis::parse(v)?,
        };
        let y = match y {
            "top" => Axis::Fraction(0.),
            "bottom" => Axis::Fraction(1.),
            "center" => Axis::Fraction(0.5),
            v => Axis::parse(v)?,
        };
        Ok(Self(x, y))
    }
}
pub(super) fn angle(s: &str) -> Result<f32, String> {
    let s = s.trim();
    for (suffix, factor) in [("turn", TAU), ("grad", TAU / 400.), ("rad", 1.)] {
        if let Some(v) = s.strip_suffix(suffix) {
            return Ok(scalar(v)? * factor);
        }
    }
    Ok(dimension(s, "deg")?.to_radians())
}

#[derive(Debug, Clone, Copy, PartialEq)]
pub(crate) struct Transform {
    pub x: f32,
    pub y: f32,
    pub angle: f32,
    pub scale: f32,
    // Off-axis terms handle skew, matrix() and nonuniform scales. Keep
    // rotations separate to interpolate a full turn rather than two identities.
    linear: [f32; 4],
    relative: [f32; 4],
    // Root plane rotations (x,y), z and inverse perspective length.
    projection: Option<[f32; 4]>,
}
impl Default for Transform {
    fn default() -> Self {
        Self {
            x: 0.,
            y: 0.,
            angle: 0.,
            scale: 1.,
            linear: [1., 0., 0., 1.],
            relative: [0.; 4],
            projection: None,
        }
    }
}
// Decompose Rodrigues' rotation into Ry * Rx * Rz. Existing nested planes
// and projected GPU roots both apply a 2D roll before the two camera axes.
fn oblique_rotation(axis: [f32; 3], angle: f32) -> Result<[f32; 3], String> {
    let [x, y, z] = axis.map(f64::from);
    let length = x.hypot(y).hypot(z);
    if !length.is_finite() || length == 0. || !angle.is_finite() {
        return Err("invalid rotation".into());
    }
    let (x, y, z) = (x / length, y / length, z / length);
    let (s, c) = f64::from(angle).sin_cos();
    let d = 1. - c;
    let m10 = x * y * d + z * s;
    let m11 = c + y * y * d;
    let m12 = y * z * d - x * s;
    let rx = (-m12).atan2(m10.hypot(m11));
    let (ry, rz) = if m10.hypot(m11) < 1e-8 {
        // At gimbal lock roll and yaw are dependent. Preserve their combined yaw.
        ((y * s - z * x * d).atan2(c + x * x * d), 0.)
    } else {
        ((x * z * d + y * s).atan2(c + z * z * d), m10.atan2(m11))
    };
    Ok([rx as f32, ry as f32, rz as f32])
}

impl Transform {
    /// Append an affine animation in local coordinates. Keep width/height
    /// translation factors symbolic until the final layout is known.
    pub(crate) fn append(self, effect: Self) -> Self {
        let linear = |t: Self| {
            let [a, b, c, d] = t.linear;
            let mut m = Transform2D::new(a, b, c, d, 0., 0.);
            m.scale(t.scale, t.scale);
            m.rotate(t.angle);
            m
        };
        let base = linear(self);
        let [a, b, c, d, _, _] = (linear(effect) * base).0;
        let (tx, ty) = base.transform_point(effect.x, effect.y);
        let mut out = Self {
            x: self.x + tx,
            y: self.y + ty,
            linear: [a, b, c, d],
            projection: self.projection,
            ..Self::default()
        };
        for i in [0, 2] {
            let (x, y) = base.transform_point(effect.relative[i], effect.relative[i + 1]);
            out.relative[i] = self.relative[i] + x;
            out.relative[i + 1] = self.relative[i + 1] + y;
        }
        out
    }
    pub(super) fn offset_anchor(&mut self, anchor: Origin) {
        match anchor.0 {
            Axis::Fraction(x) => self.relative[0] -= x,
            Axis::Px(x) => self.x -= x,
        }
        match anchor.1 {
            Axis::Fraction(y) => self.relative[3] -= y,
            Axis::Px(y) => self.y -= y,
        }
    }
    pub fn projection(self) -> Option<[f32; 4]> {
        self.projection
    }
    pub fn has_projection(self) -> bool {
        self.projection.is_some()
    }
    pub fn parse(mut s: &str) -> Result<Self, String> {
        let mut out = Self::default();
        if s == "none" {
            return Ok(out);
        }
        if s.is_empty() {
            return Err("empty transform".into());
        }
        let mut m = Transform2D::identity();
        let mut plane_order = 0;
        while !s.is_empty() {
            let (name, args) = s.split_once('(').ok_or("expected transform function")?;
            let (args, rest) = args.split_once(')').ok_or("unterminated transform")?;
            s = rest.trim_start();
            // Preserve the existing plane composition order. A signed unit
            // direction is enough for any axis-aligned rotate3d vector.
            let mut sign = 1.;
            let (name, args) = if name == "rotate3d" {
                let mut fields = args.split(',');
                let mut next = || scalar(fields.next().ok_or("missing rotation axis")?);
                let (x, y, z) = (next()?, next()?, next()?);
                let angle = fields.next().ok_or("missing rotation angle")?;
                if fields.next().is_some() {
                    return Err("extra rotation arguments".into());
                }
                let (axis, direction) = match (x, y, z) {
                    (0., 0., 0.) => {
                        self::angle(angle)?;
                        continue;
                    }
                    (x, 0., 0.) => ("rotateX", x),
                    (0., y, 0.) => ("rotateY", y),
                    (0., 0., z) => ("rotateZ", z),
                    _ => {
                        if plane_order >= 3 {
                            return Err(
                                "oblique rotate3d must precede other rotations and scaling".into(),
                            );
                        }
                        let [rx, ry, rz] = oblique_rotation([x, y, z], self::angle(angle)?)?;
                        let plane = out.projection.get_or_insert([0.; 4]);
                        plane[0] = rx;
                        plane[1] = ry;
                        out.angle += rz;
                        m.premultiply(&Transform2D::rotation(rz));
                        plane_order = 5;
                        continue;
                    }
                };
                sign = direction.signum();
                (axis, angle)
            } else if name == "scale3d" {
                let (xy, z) = args.rsplit_once(',').ok_or("missing z scale")?;
                if !xy.contains(',') || scalar(z)? != 1. {
                    return Err("scale3d requires x,y,1".into());
                }
                ("scale", xy)
            } else {
                (name, args)
            };
            let (name, args) = if name == "translate3d" {
                if plane_order >= 2 {
                    return Err("translate3d must precede rotations and scaling".into());
                }
                let (xy, z) = args
                    .rsplit_once(',')
                    .ok_or("translate3d requires three lengths")?;
                if !xy.contains(',') {
                    return Err("translate3d requires three lengths".into());
                }
                out.projection.get_or_insert([0.; 4])[2] = dimension(z, "px")?;
                ("translate", xy)
            } else {
                (name, args)
            };
            let [a, b, c, d, _, _] = m.0;
            let pair = |default| args.split_once(',').unwrap_or((args, default));
            // The GPU pass implements one camera order. Reject lists whose
            // CSS composition would require a different projection.
            let order = match name {
                "perspective" => 1,
                "translateZ" => 2,
                "rotateY" => 3,
                "rotateX" => 4,
                _ => 5,
            };
            if order < 5 {
                if order <= plane_order {
                    return Err(
                        "expected perspective, translateZ, rotateY, rotateX in that order".into(),
                    );
                }
                let projection = out.projection.get_or_insert([0.; 4]);
                match name {
                    "perspective" => {
                        let px = dimension(args, "px")?;
                        if px <= 0. {
                            return Err("perspective requires a positive distance".into());
                        }
                        projection[3] = 1. / px.max(1.);
                    }
                    "translateZ" => projection[2] = dimension(args, "px")?,
                    "rotateY" => projection[1] = sign * angle(args)?,
                    _ => projection[0] = sign * angle(args)?,
                }
                plane_order = order;
                continue;
            }
            plane_order = 5;
            match name {
                "translateX" | "translateY" | "translate" => {
                    let (x, y) = match name {
                        "translateX" => (args, "0"),
                        "translateY" => ("0", args),
                        _ => pair("0"),
                    };
                    match Axis::parse(x)? {
                        Axis::Fraction(v) => {
                            out.relative[0] += a * v * out.scale;
                            out.relative[1] += b * v * out.scale
                        }
                        Axis::Px(v) => {
                            out.x += a * v * out.scale;
                            out.y += b * v * out.scale
                        }
                    }
                    match Axis::parse(y)? {
                        Axis::Fraction(v) => {
                            out.relative[2] += c * v * out.scale;
                            out.relative[3] += d * v * out.scale
                        }
                        Axis::Px(v) => {
                            out.x += c * v * out.scale;
                            out.y += d * v * out.scale
                        }
                    }
                }
                "rotate" | "rotateZ" => {
                    let rad = sign * angle(args)?;
                    out.angle += rad;
                    m.premultiply(&Transform2D::rotation(rad));
                }
                "scale" if !args.contains(',') => out.scale *= scalar(args)?,
                "scale" | "scaleX" | "scaleY" => {
                    let (x, y) = match name {
                        "scaleX" => (args, "1"),
                        "scaleY" => ("1", args),
                        _ => pair("1"),
                    };
                    m.premultiply(&Transform2D::scaling(scalar(x)?, scalar(y)?));
                }
                "skew" | "skewX" | "skewY" => {
                    let (x, y) = match name {
                        "skewX" => (args, "0"),
                        "skewY" => ("0", args),
                        _ => pair("0"),
                    };
                    m.premultiply(&Transform2D::new(
                        1.,
                        angle(y)?.tan(),
                        angle(x)?.tan(),
                        1.,
                        0.,
                        0.,
                    ));
                }
                "matrix" | "matrix3d" => {
                    let values = args.split(',').map(scalar).collect::<Result<Vec<_>, _>>()?;
                    let [i, j, k, l, x, y] = match (name, values.as_slice()) {
                        ("matrix", &[i, j, k, l, x, y])
                        | (
                            "matrix3d",
                            &[i, j, 0., 0., k, l, 0., 0., 0., 0., 1., 0., x, y, 0., 1.],
                        ) => [i, j, k, l, x, y],
                        _ => {
                            return Err(
                                "expected six matrix coefficients or a planar matrix3d".into()
                            );
                        }
                    };
                    out.x += (a * x + c * y) * out.scale;
                    out.y += (b * x + d * y) * out.scale;
                    m.premultiply(&Transform2D::new(i, j, k, l, 0., 0.));
                }
                _ => return Err(format!("unsupported transform {name}")),
            }
        }
        m.rotate(-out.angle);
        out.linear.copy_from_slice(&m.0[..4]);
        Ok(out)
    }
    #[cfg(test)]
    pub fn matrix(self, r: Rect) -> Transform2D {
        self.around(r, Origin::default())
    }
    pub fn around(self, r: Rect, origin: Origin) -> Transform2D {
        let (x, y) = origin.point(r);
        let [a, b, c, d] = self.linear;
        let [u, v, w, z] = self.relative;
        let tx = x + self.x + u * r.w + w * r.h;
        let ty = y + self.y + v * r.w + z * r.h;
        // Preserve the origin-relative rounding of the general composition.
        if self.angle == 0. && self.scale == 1. && self.linear == [1., 0., 0., 1.] {
            return Transform2D::translation(tx - x, ty - y);
        }
        let mut m = Transform2D::translation(-x, -y) * Transform2D::new(a, b, c, d, 0., 0.);
        m.scale(self.scale, self.scale);
        m.rotate(self.angle);
        m.translate(tx, ty);
        m
    }
}
impl Mix for Transform {
    fn mix(self, b: Self, t: f32) -> Self {
        Self {
            x: self.x.mix(b.x, t),
            y: self.y.mix(b.y, t),
            angle: self.angle.mix(b.angle, t),
            scale: self.scale.mix(b.scale, t),
            linear: self.linear.mix(b.linear, t),
            relative: self.relative.mix(b.relative, t),
            projection: if self.projection.is_none() && b.projection.is_none() {
                None
            } else {
                Some(
                    self.projection
                        .unwrap_or_default()
                        .mix(b.projection.unwrap_or_default(), t),
                )
            },
        }
    }
}

impl Transform {
    pub(crate) fn gpu_pose(self, r: Rect) -> Result<[f32; 4], String> {
        if self.projection.is_some()
            || self
                .linear
                .iter()
                .zip([1., 0., 0., 1.])
                .any(|(v, w)| (v - w).abs() > 0.00001)
        {
            return Err("GPU motion requires translation, rotation and uniform scale".into());
        }
        let [u, v, w, z] = self.relative;
        Ok([
            self.x + u * r.w + w * r.h,
            self.y + v * r.w + z * r.h,
            self.angle,
            self.scale,
        ])
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    fn check(p: (f32, f32), x: f32, y: f32) {
        assert!((p.0 - x).abs() < 0.001 && (p.1 - y).abs() < 0.001, "{p:?}")
    }
    #[test]
    fn reject_unrepresentable_camera_order() {
        for s in [
            "rotateX(30deg) rotateY(20deg)",
            "rotateY(10deg) rotateY(20deg)",
            "perspective(-1px)",
            "scale(2) translateZ(1px)",
        ] {
            assert!(Transform::parse(s).is_err(), "{s}")
        }
    }
    #[test]
    fn compose_around_custom_origin() {
        let r = Rect::new(20., 30., 100., 60.);
        let t = Transform::parse("translateX(50%) rotate(.25turn) scale(2,3)").unwrap();
        let m = t.around(r, Origin::parse("top left").unwrap());
        check(m.transform_point(21., 32.), 64., 32.);
        let skew = Transform::parse("skewX(45deg) matrix(1,0,0,1,0,2)").unwrap();
        check(skew.matrix(r).transform_point(70., 60.), 72., 62.);
        let t = Transform::parse("scaleX(2) translateY(25%) rotateZ(1turn)").unwrap();
        check(t.matrix(r).transform_point(70., 60.), 70., 75.);
    }
}

#[test]
fn translation_preserves_origin_rounding_and_relative_offsets() {
    let origin = Origin::parse("25% 75%").unwrap();
    let t = Transform {
        x: 1.33,
        y: -0.3,
        relative: [0.2, 0.125, 0.6, -0.7],
        ..Default::default()
    };
    for x in [0., 1000., 1e7] {
        let r = Rect::new(x, -x, 41., 73.);
        let (a, b) = origin.point(r);
        let mut expected = Transform2D::translation(-a, -b);
        expected.translate(
            a + t.x + 0.2 * r.w + 0.6 * r.h,
            b + t.y + 0.125 * r.w - 0.7 * r.h,
        );
        assert_eq!(t.around(r, origin), expected);
    }
}
