//! CSS box decoration and compositing. Distances stay in logical pixels until paint.
use crate::{
    paint::{Canvas, Color, Paint, Path, Rect},
    style::color,
};
use cssparser::{Parser, Token};

mod gradient;
use gradient::Gradient;

// Keep commas and whitespace inside functions (e.g. rgba()) and quoted URLs intact.
fn list(s: &str) -> Result<Vec<&str>, String> {
    Parser::new(s)
        .parse_comma_separated::<_, _, ()>(|p| {
            let start = p.position();
            p.next()?;
            while p.next().is_ok() {}
            Ok(p.slice_from(start).trim())
        })
        .map_err(|_| format!("invalid list {s}"))
}
fn parts(s: &str) -> Result<Vec<&str>, String> {
    let mut p = Parser::new(s);
    let mut out = Vec::new();
    while !p.is_exhausted() {
        let start = p.position();
        match p.next().map_err(|_| format!("invalid value {s}"))? {
            Token::Function(_) => p
                .parse_nested_block::<_, _, ()>(|block| {
                    while block.next().is_ok() {}
                    Ok(())
                })
                .map_err(|_| format!("invalid function {s}"))?,
            Token::BadUrl(_) | Token::BadString(_) => return Err(format!("invalid value {s}")),
            _ => (),
        }
        out.push(p.slice_from(start).trim());
    }
    Ok(out)
}
fn function(s: &str) -> Result<(&str, &str), String> {
    s.strip_suffix(')')
        .and_then(|v| v.split_once('('))
        .map(|(k, v)| (k, v.trim()))
        .ok_or_else(|| format!("expected function in {s}"))
}
fn number(s: &str) -> Result<f32, String> {
    s.parse::<f32>()
        .ok()
        .filter(|x| x.is_finite())
        .ok_or_else(|| format!("invalid number {s}"))
}
fn px(s: &str) -> Result<f32, String> {
    if s == "0" {
        return Ok(0.);
    }
    number(
        s.strip_suffix("px")
            .ok_or_else(|| format!("expected a pixel length in {s}"))?,
    )
}
fn angle(s: &str) -> Result<f32, String> {
    if let Some(v) = s.strip_suffix("deg") {
        return Ok(number(v)?.to_radians());
    }
    if let Some(v) = s.strip_suffix("turn") {
        return Ok(number(v)? * std::f32::consts::TAU);
    }
    if let Some(v) = s.strip_suffix("rad") {
        return number(v);
    }
    if s == "0" {
        return Ok(0.);
    }
    Err(format!("invalid angle {s}"))
}
#[derive(Debug, Clone, Copy)]
enum Length {
    Px(f32),
    Fraction(f32),
}
impl Length {
    fn parse(s: &str) -> Result<Self, String> {
        if let Some(v) = s.strip_suffix('%') {
            Ok(Self::Fraction(number(v)? / 100.))
        } else {
            Ok(Self::Px(px(s)?))
        }
    }
    fn resolve(self, reference: f32) -> f32 {
        match self {
            Self::Px(v) => v,
            Self::Fraction(v) => reference * v,
        }
    }
}

enum Background {
    Color(Color),
    Gradient(Gradient),
}
impl Background {
    fn parse(s: &str) -> Result<Self, String> {
        if let Ok(c) = color(s) {
            return Ok(Self::Color(c));
        }
        Gradient::parse(s).map(Self::Gradient)
    }
}

#[derive(Default)]
pub(crate) struct Decoration {
    backgrounds: Vec<Background>,
}
impl Decoration {
    pub fn set(&mut self, key: &str, v: &str) -> Result<bool, String> {
        match key {
            "background" | "background-image" => {
                self.backgrounds = if v == "none" {
                    vec![]
                } else {
                    list(v)?
                        .into_iter()
                        .map(Background::parse)
                        .collect::<Result<_, _>>()?
                }
            }
            _ => return Ok(false),
        }
        Ok(true)
    }
    pub fn paint(&self, c: &mut Canvas, r: Rect, bg: Color, border: Option<Color>, radius: f32) {
        if r.w <= 0. || r.h <= 0. {
            return;
        }
        let mut path = Path::new();
        path.rounded_rect(r.x, r.y, r.w, r.h, radius);
        if bg.a > 0. {
            c.vg.fill_path(&path, &Paint::color(bg))
        }
        for layer in self.backgrounds.iter().rev() {
            let paint = match layer {
                Background::Color(value) => Paint::color(*value),
                Background::Gradient(g) => g.paint(r),
            };
            c.vg.fill_path(&path, &paint)
        }
        if let Some(border) = border {
            let mut edge = Path::new();
            let b = r.inset(0.5);
            edge.rounded_rect(b.x, b.y, b.w, b.h, radius);
            c.vg.stroke_path(&edge, &Paint::color(border));
        }
    }
}
