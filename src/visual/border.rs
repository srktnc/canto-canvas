use super::corners::{Shape, outline};
use super::*;
use femtovg::{FillRule, LineCap};

pub(super) fn quad<T: Copy>(vals: &[T]) -> Result<[T; 4], String> {
    match vals {
        [a] => Ok([*a; 4]),
        [a, b] => Ok([*a, *b, *a, *b]),
        [a, b, c] => Ok([*a, *b, *c, *b]),
        [a, b, c, d] => Ok([*a, *b, *c, *d]),
        _ => Err("expected one to four values".into()),
    }
}

#[derive(Clone, Copy, Default, PartialEq)]
enum Stroke {
    None,
    #[default]
    Solid,
    Dashed,
    Dotted,
    Double,
    Inset,
    Outset,
    Groove,
    Ridge,
}
impl Stroke {
    fn relief(self) -> bool {
        matches!(
            self,
            Self::Inset | Self::Outset | Self::Groove | Self::Ridge
        )
    }

    fn parse(v: &str) -> Result<Self, String> {
        match v {
            "solid" => Ok(Self::Solid),
            "none" | "hidden" => Ok(Self::None),
            "dashed" => Ok(Self::Dashed),
            "dotted" => Ok(Self::Dotted),
            "double" => Ok(Self::Double),
            "inset" => Ok(Self::Inset),
            "outset" => Ok(Self::Outset),
            "groove" => Ok(Self::Groove),
            "ridge" => Ok(Self::Ridge),
            _ => Err(format!("unknown border style {v}")),
        }
    }
}

fn width(v: &str) -> Result<f32, String> {
    match v {
        "thin" => Ok(1.),
        "medium" => Ok(3.),
        "thick" => Ok(5.),
        _ => non_negative(px(v)?),
    }
}

#[derive(Clone, Copy, Default, PartialEq)]
struct Side {
    width: Option<f32>,
    color: Option<Color>,
    style: Stroke,
}
impl Side {
    fn parse(v: &str) -> Result<Self, String> {
        let mut side = Side {
            width: Some(3.),
            style: Stroke::None,
            color: None,
        };
        for arg in parts(v)? {
            if let Ok(value) = width(arg) {
                side.width = Some(value)
            } else if let Ok(style) = Stroke::parse(arg) {
                side.style = style
            } else {
                side.color = Some(color(arg)?)
            }
        }
        Ok(side)
    }
    fn thickness(self) -> f32 {
        if self.style == Stroke::None {
            0.
        } else {
            self.width.unwrap_or(0.)
        }
    }
    fn draw(self, c: &mut Canvas, r: Rect, radii: [f32; 4], shapes: [Shape; 4], side: usize) {
        // Preserve the original one-pixel paint-only border when only a color is set.
        let w = if self.width.is_none() && self.color.is_some() && self.style != Stroke::None {
            1.
        } else {
            self.thickness()
        };
        let w = w.min(r.w.min(r.h) * 0.5);
        if w <= 0. {
            return;
        }
        let mut ink = Paint::color(self.color.unwrap_or_else(Color::white));
        ink.set_line_width(w);
        let line = |c: &mut Canvas, d: f32, ink: &Paint| {
            let mut p = Path::new();
            outline(&mut p, r.inset(d), radii.map(|v| (v - d).max(0.)), shapes);
            c.vg.stroke_path(&p, ink)
        };
        match self.style {
            style if style.relief() => {
                let base = self.color.unwrap_or_else(Color::white);
                let upper = matches!(side, 0 | 3);
                let dark = upper == matches!(style, Stroke::Inset | Stroke::Groove);
                let bands = if matches!(style, Stroke::Groove | Stroke::Ridge) {
                    2
                } else {
                    1
                };
                let thickness = w / bands as f32;
                for i in 0..bands {
                    let tint = |v: f32| {
                        if dark == (i == 0) {
                            v * 0.65
                        } else {
                            v + (1. - v) * 0.35
                        }
                    };
                    let mut band = Paint::color(Color::rgbaf(
                        tint(base.r),
                        tint(base.g),
                        tint(base.b),
                        base.a,
                    ));
                    band.set_line_width(thickness);
                    line(c, (i as f32 + 0.5) * thickness, &band);
                }
                return;
            }
            Stroke::Dotted => {
                ink.set_line_dash(&[0.01, w * 2.]);
                ink.set_line_cap(LineCap::Round);
            }
            Stroke::Dashed => ink.set_line_dash(&[w * 3., w * 2.]),
            Stroke::Double if w >= 3. => {
                ink.set_line_width(w / 3.);
                line(c, w / 6., &ink);
                line(c, w * 5. / 6., &ink);
                return;
            }
            _ => (),
        }
        line(c, w / 2., &ink)
    }
}

#[derive(Default, Clone)]
pub(super) struct Border {
    sides: [Side; 4],
    pub(super) radii: [Option<Length>; 4],
    pub(super) shapes: [Shape; 4],
}
impl Decoration {
    pub fn corner(&mut self, key: &str, v: &str, rtl: bool) -> Result<bool, String> {
        self.border.corners(key, v, rtl)
    }
    /// Resolve logical border sides before applying the existing physical
    /// longhands, so mixed rules retain their CSS cascade order.
    pub fn logical_border(&mut self, key: &str, v: &str, rtl: bool) -> Result<bool, String> {
        let (start, end) = if rtl {
            ("right", "left")
        } else {
            ("left", "right")
        };
        let Some(suffix) = key.strip_prefix("border-") else {
            return Ok(false);
        };
        let (a, b, tail) = if let Some(t) = suffix.strip_prefix("inline") {
            (start, end, t)
        } else if let Some(t) = suffix.strip_prefix("block") {
            ("top", "bottom", t)
        } else {
            let corner = match suffix {
                "start-start-radius" => ("top", start),
                "start-end-radius" => ("top", end),
                "end-start-radius" => ("bottom", start),
                "end-end-radius" => ("bottom", end),
                _ => return Ok(false),
            };
            return self
                .border
                .set(&format!("border-{}-{}-radius", corner.0, corner.1), v);
        };
        if let Some(t) = tail.strip_prefix("-start") {
            return self.border.set(&format!("border-{a}{t}"), v);
        }
        if let Some(t) = tail.strip_prefix("-end") {
            return self.border.set(&format!("border-{b}{t}"), v);
        }
        let (x, y) = if tail.is_empty() {
            (v, v)
        } else {
            if !matches!(tail, "-width" | "-style" | "-color") {
                return Ok(false);
            }
            match parts(v)?.as_slice() {
                [x] => (*x, *x),
                [x, y] => (*x, *y),
                _ => return Err(format!("invalid {key}")),
            }
        };
        self.border.set(&format!("border-{a}{tail}"), x)?;
        self.border.set(&format!("border-{b}{tail}"), y)
    }
}

impl Border {
    pub(super) fn color(&self) -> Option<Color> {
        let c = self.sides[0].color;
        self.sides
            .iter()
            .all(|s| s.color == c)
            .then_some(c)
            .flatten()
    }
    pub(super) fn draw_tinted(&self, c: &mut Canvas, r: Rect, ink: Option<Color>) {
        if let Some(ink) = ink {
            let mut border = self.clone();
            for side in &mut border.sides {
                side.color = Some(ink);
            }
            border.draw(c, r);
        } else {
            self.draw(c, r);
        }
    }
    pub fn uniform(&self, r: Rect) -> Option<(f32, f32, Color)> {
        if self.shapes != [Shape::Round; 4] {
            return None;
        }
        let side = self.sides[0];
        let radii = self.radii(r);
        if !self.sides.iter().all(|&s| s == side)
            || !radii.iter().all(|&n| n == radii[0])
            || !matches!(side.style, Stroke::None | Stroke::Solid)
        {
            return None;
        }
        let width = if side.style == Stroke::Solid && side.width.is_none() && side.color.is_some() {
            1.
        } else {
            side.thickness()
        };
        Some((radii[0], width, side.color.unwrap_or_else(Color::white)))
    }
    pub fn widths(&self) -> [f32; 4] {
        self.sides.map(Side::thickness)
    }
    pub fn radii(&self, r: Rect) -> [f32; 4] {
        self.radii
            .map(|v| v.map_or(0., |length| length.resolve(r.w.min(r.h))))
    }
    pub fn set(&mut self, key: &str, v: &str) -> Result<bool, String> {
        let Some(prop) = key.strip_prefix("border") else {
            return Ok(false);
        };
        let corners = [
            "-top-left-radius",
            "-top-right-radius",
            "-bottom-right-radius",
            "-bottom-left-radius",
        ];
        let radius = |s: &str| -> Result<Option<Length>, String> {
            let n = Length::parse(s)?;
            non_negative(n.resolve(1.))?;
            Ok(Some(n))
        };
        if let Some(i) = corners.iter().position(|s| *s == prop) {
            self.radii[i] = radius(v)?;
            return Ok(true);
        }
        if prop == "-radius" {
            self.radii = quad(
                &parts(v)?
                    .into_iter()
                    .map(radius)
                    .collect::<Result<Vec<_>, _>>()?,
            )?;
            return Ok(true);
        }
        let directions = ["-top", "-right", "-bottom", "-left"];
        let index = directions.iter().position(|&side| prop.starts_with(side));
        let tail = index.map_or(prop, |i| &prop[directions[i].len()..]);
        let values = if tail.is_empty() || index.is_some() {
            [v; 4]
        } else {
            quad(&parts(v)?)?
        };
        for (i, (side, field)) in self.sides.iter_mut().zip(values).enumerate() {
            if index.is_some_and(|idx| idx != i) {
                continue;
            }
            match tail {
                "" => *side = Side::parse(field)?,
                "-width" => side.width = Some(width(field)?),
                "-color" => side.color = Some(color(field)?),
                "-style" => side.style = Stroke::parse(field)?,
                _ => return Ok(false),
            }
        }
        Ok(true)
    }
    pub fn draw(&self, c: &mut Canvas, r: Rect) {
        let radii = self.radii(r);
        if !self.sides[0].style.relief() && self.sides.iter().all(|s| *s == self.sides[0]) {
            self.sides[0].draw(c, r, radii, self.shapes, 0);
            return;
        }
        let points = [
            (r.x, r.y),
            (r.x + r.w, r.y),
            (r.x + r.w, r.y + r.h),
            (r.x, r.y + r.h),
        ];
        let (cx, cy) = r.center();
        for (i, side) in self.sides.iter().enumerate() {
            let mut wedge = Path::new();
            wedge.move_to(cx, cy);
            let (x, y) = points[i];
            wedge.line_to(x, y);
            let (x, y) = points[(i + 1) % 4];
            wedge.line_to(x, y);
            wedge.close();
            c.vg.save();
            c.vg.clip_path(&wedge, FillRule::NonZero);
            side.draw(c, r, radii, self.shapes, i);
            c.vg.restore();
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn widths_and_radii() {
        let mut b = Border::default();
        b.set("border", "2px dashed #FFFFFF").unwrap();
        b.set("border-width", "1px 2px 4px").unwrap();
        b.set("border-bottom-style", "none").unwrap();
        b.set("border-radius", "4px 50%").unwrap();
        assert_eq!(b.widths(), [1., 2., 0., 2.]);
        assert_eq!(b.radii(Rect::new(0., 0., 100., 60.)), [4., 30., 4., 30.]);
    }
}

#[test]
#[ignore = "requires a GPU"]
fn relief_shading_and_radial_extent_reach_pixels() {
    use crate::{shader::viewport, snapshot::read_rgba, ui::Ui, window::Gpu};
    let (gpu, _) = Gpu::new(&wgpu::Instance::default(), None);
    let mut c = Canvas::new(&gpu);
    let target = viewport(&gpu, &mut c, "relief", 100, 100).unwrap();
    for style in ["inset", "outset", "groove", "ridge"] {
        let mut ui=Ui::parse("<Window/>",&format!("Window{{border:12px {style} #888888;background:radial-gradient(circle 20px at center,red,blue)}}")).unwrap();
        ui.try_layout(100., 100.).unwrap();
        c.frame(&gpu, &target, 1., |c, _| ui.draw(c, |_, _| {}));
        let bytes = read_rgba(&gpu, &target).unwrap();
        let red = |y: usize| bytes[(y * 100 + 50) * 4];
        assert_eq!(
            red(2) < red(97),
            matches!(style, "inset" | "groove"),
            "{style}"
        );
        assert_eq!(
            red(2).abs_diff(red(9)) > 20,
            matches!(style, "ridge" | "groove")
        );
        assert!(red(50) > 200 && red(75) < 20);
    }
}
