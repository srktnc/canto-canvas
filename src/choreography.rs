//! Motion tools for custom canvas elements.
use crate::{motion::Mix, paint::Path};
pub use canto_animation::{DragSpring, LottieTransform, Pose, Timeline, cubic_bezier};
use kurbo::{BezPath, PathEl, Point};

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

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn svg_shape_validation() {
        assert!(Morph::new("M0 0L20 0Z", "M0 0Q0 10 20 0Z").is_err());
        Morph::new("M0 0L2 0Z", "M0 0L5 0Z").unwrap().sample(0.5);
    }
}
