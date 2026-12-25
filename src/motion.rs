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
