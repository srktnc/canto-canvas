use super::*;

#[derive(Clone, Copy, Debug, PartialEq)]
pub(crate) struct Shadow {
    pub x: f32,
    pub y: f32,
    pub blur: f32,
    pub spread: f32,
    pub ink: Color,
    pub inset: bool,
}
impl Shadow {
    pub fn parse(s: &str, allow_box: bool) -> Result<Self, String> {
        let mut values = vec![];
        let mut inset = false;
        let mut shade = None;
        for field in parts(s)? {
            if field == "inset" && allow_box && !inset {
                inset = true
            } else if let Ok(v) = px(field) {
                values.push(v)
            } else if shade.is_none() {
                shade = Some(color(field)?)
            } else {
                return Err(format!("invalid shadow {s}"));
            }
        }
        if values.len() < 2 || values.len() > if allow_box { 4 } else { 3 } {
            return Err(format!("invalid shadow lengths in {s}"));
        }
        values.resize(4, 0.);
        Ok(Self {
            x: values[0],
            y: values[1],
            blur: non_negative(values[2])?,
            spread: values[3],
            ink: shade.unwrap_or_else(Color::black),
            inset,
        })
    }

    // Box gradients approximate the penumbra while avoiding a layer per shadow.
    pub(super) fn paint(
        self,
        c: &mut Canvas,
        r: Rect,
        radii: [f32; 4],
        shapes: [corners::Shape; 4],
    ) {
        let spread = if self.inset {
            -self.spread
        } else {
            self.spread
        };
        let mut b = r.inset(-spread);
        b.x += self.x;
        b.y += self.y;
        let mut path = Path::new();
        corners::outline(&mut path, r, radii, shapes);
        if b.w <= 0. || b.h <= 0. {
            if self.inset {
                c.vg.fill_path(&path, &Paint::color(self.ink))
            }
            return;
        }
        let mut transparent = self.ink;
        transparent.a = 0.;
        let (inner, outer) = if self.inset {
            (transparent, self.ink)
        } else {
            (self.ink, transparent)
        };
        let radius = (radii[0] + spread).clamp(0., b.w.min(b.h) * 0.5);
        let paint = Paint::box_gradient(b.x, b.y, b.w, b.h, radius, self.blur * 2., inner, outer);
        if !self.inset {
            let padding = self.x.abs().max(self.y.abs()) + self.blur * 2. + spread.max(0.) + 1.;
            let out = r.inset(-padding);
            path.rect(out.x, out.y, out.w, out.h);
        }
        c.vg.fill_path(&path, &paint.with_fill_rule(femtovg::FillRule::EvenOdd));
    }
}
