//! Physical corner order is top-left, top-right, bottom-right, bottom-left.
//! The Level 4 side shorthands use reading order, including the bottom edge.
use super::{Length, Path, Rect, border::quad, non_negative, number, parts};

#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub(super) enum Shape {
    #[default]
    Round,
    Square,
    Notch,
    Curve(f32),
}
impl Shape {
    fn parse(token: &str) -> Result<Self, String> {
        Ok(match token {
            "round" => Self::Round,
            "square" => Self::Square,
            "notch" => Self::Notch,
            "bevel" => Self::Curve(0.),
            "scoop" => Self::Curve(-1.),
            "squircle" => Self::Curve(2.),
            _ => {
                let k = token
                    .strip_prefix("superellipse(")
                    .and_then(|s| s.strip_suffix(')'))
                    .ok_or_else(|| format!("unknown corner shape {token}"))?;
                Self::Curve(number(k)?.clamp(-10., 10.))
            }
        })
    }
}
/// Return the affected corners in axis order.
fn indices(key: &str, rtl: bool) -> Option<&'static [usize]> {
    Some(match key {
        "" => &[0, 1, 2, 3],
        "top-left" => &[0],
        "top-right" => &[1],
        "bottom-right" => &[2],
        "bottom-left" => &[3],
        "top" => &[0, 1],
        "right" => &[1, 2],
        "bottom" => &[3, 2],
        "left" => &[0, 3],
        "block-start" => {
            if rtl {
                &[1, 0]
            } else {
                &[0, 1]
            }
        }
        "block-end" => {
            if rtl {
                &[2, 3]
            } else {
                &[3, 2]
            }
        }
        "inline-start" => {
            if rtl {
                &[1, 2]
            } else {
                &[0, 3]
            }
        }
        "inline-end" => {
            if rtl {
                &[0, 3]
            } else {
                &[1, 2]
            }
        }
        "start-start" => {
            if rtl {
                &[1]
            } else {
                &[0]
            }
        }
        "start-end" => {
            if rtl {
                &[0]
            } else {
                &[1]
            }
        }
        "end-end" => {
            if rtl {
                &[3]
            } else {
                &[2]
            }
        }
        "end-start" => {
            if rtl {
                &[2]
            } else {
                &[3]
            }
        }
        _ => return None,
    })
}
impl super::border::Border {
    pub(super) fn corners(&mut self, key: &str, v: &str, rtl: bool) -> Result<bool, String> {
        let (name, set_size, set_shape) = if let Some(k) = key
            .strip_prefix("border-")
            .and_then(|k| k.strip_suffix("-radius"))
        {
            (k, true, false)
        } else if key == "corner" {
            ("", true, true)
        } else if let Some(k) = key.strip_prefix("corner-") {
            match k {
                "shape" => ("", false, true),
                _ => {
                    if let Some(k) = k.strip_suffix("-shape") {
                        (k, false, true)
                    } else {
                        (k, true, true)
                    }
                }
            }
        } else {
            return Ok(false);
        };
        let Some(ids) = indices(name, rtl) else {
            return Ok(false);
        };
        let mut shapes = vec![];
        let mut sizes = vec![];
        for item in parts(v)? {
            if set_size && let Ok(n) = Length::parse(item) {
                non_negative(n.resolve(1.))?;
                sizes.push(n);
            } else if set_shape {
                shapes.push(Shape::parse(item)?)
            } else {
                return Err(format!("invalid corner radius {item}"));
            }
        }
        if sizes.len() > ids.len() || shapes.len() > ids.len() {
            return Err(format!("too many values for {key}"));
        }
        let radius = if sizes.is_empty() {
            [Length::Px(0.); 4]
        } else {
            quad(&sizes)?
        };
        let shape = if shapes.is_empty() {
            [Shape::Round; 4]
        } else {
            quad(&shapes)?
        };
        for (i, &id) in ids.iter().enumerate() {
            if set_size {
                self.radii[id] = Some(radius[i]);
            }
            if set_shape {
                self.shapes[id] = shape[i];
            }
        }
        Ok(true)
    }
}
pub(super) fn outline(p: &mut Path, r: Rect, radii: [f32; 4], shapes: [Shape; 4]) {
    if shapes == [Shape::Round; 4] {
        p.rounded_rect_varying(r.x, r.y, r.w, r.h, radii[0], radii[1], radii[2], radii[3]);
        return;
    }
    for i in 0..4 {
        let d = radii[i].min(r.w.min(r.h) * 0.5).max(0.);
        let xy = |x: f32, y: f32| match i {
            0 => (r.x + d * x, r.y + d * y),
            1 => (r.x + r.w - d * y, r.y + d * x),
            2 => (r.x + r.w - d * x, r.y + r.h - d * y),
            _ => (r.x + d * y, r.y + r.h - d * x),
        };
        let (x, y) = xy(0., 1.);
        if i == 0 {
            p.move_to(x, y)
        } else {
            p.line_to(x, y)
        }
        let mut point = |u: f32, v: f32| {
            let (x, y) = xy(u, v);
            p.line_to(x, y)
        };
        if d == 0. {
            continue;
        }
        match shapes[i] {
            Shape::Notch => point(1., 1.),
            Shape::Square => point(0., 0.),
            Shape::Curve(0.) => (),
            curve => {
                let k = if let Shape::Curve(k) = curve { k } else { 1. };
                let power = 2f32.powf(1. - k.abs());
                let segments = (d.sqrt() * 3.).ceil().clamp(6., 64.) as usize;
                for n in 1..segments {
                    let t = n as f32 * std::f32::consts::FRAC_PI_2 / segments as f32;
                    let (a, b) = (t.sin().powf(power), t.cos().powf(power));
                    if k < 0. {
                        point(a, b)
                    } else {
                        point(1. - b, 1. - a)
                    }
                }
            }
        }
        point(1., 0.);
    }
    p.close()
}

#[test]
fn logical_side_reverses_horizontally() {
    let mut b = super::Border::default();
    b.corners("corner-block-start", "bevel notch 8px 12px", true)
        .unwrap();
    assert_eq!(
        b.shapes,
        [Shape::Notch, Shape::Curve(0.), Shape::Round, Shape::Round]
    );
    let r = Rect::new(0., 0., 80., 80.);
    assert_eq!(b.radii(r), [12., 8., 0., 0.]);
    assert!(b.uniform(r).is_none());
    assert!(
        b.corners("corner-bottom-left-shape", "square round", false)
            .is_err()
    );
}
