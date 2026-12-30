//! CSS box decoration and compositing. Distances stay in logical pixels until paint.
use crate::{
    paint::{Canvas, Color, Paint, Path, Rect},
    style::color,
};
use cssparser::{Parser, Token};

mod border;
mod corners;
mod effects;
mod filters;
pub(crate) use filters::Filters;
mod gradient;
mod shadow;
mod slice;
use border::Border;
use femtovg::{Align, FillRule, ImageFilter, LayerEffects};
use gradient::Gradient;
pub(crate) use shadow::Shadow;
fn non_negative(n: f32) -> Result<f32, String> {
    if n >= 0. {
        Ok(n)
    } else {
        Err(format!("expected nonnegative value: {n}"))
    }
}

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

fn position(v: &str) -> Result<[Length; 2], String> {
    let values = parts(v)?;
    let (x, y) = match values.as_slice() {
        [y @ ("top" | "bottom")] => ("center", *y),
        [x] => (*x, "center"),
        [y @ ("top" | "bottom"), x] => (*x, *y),
        ["center", x @ ("left" | "right")] => (*x, "center"),
        [x, y] => (*x, *y),
        _ => return Err(format!("invalid position {v}")),
    };
    let x = match x {
        "left" => Length::Fraction(0.),
        "center" => Length::Fraction(0.5),
        "right" => Length::Fraction(1.),
        _ => Length::parse(x)?,
    };
    let y = match y {
        "top" => Length::Fraction(0.),
        "center" => Length::Fraction(0.5),
        "bottom" => Length::Fraction(1.),
        _ => Length::parse(y)?,
    };
    Ok([x, y])
}

enum Background {
    Color(Color),
    Image(String),
    Gradient(Gradient),
}
impl Background {
    fn parse(s: &str) -> Result<Self, String> {
        if s.starts_with("paint(") {
            let (_, name) = function(s)?;
            if name.is_empty()
                || !name
                    .chars()
                    .all(|c| c.is_alphanumeric() || c == '-' || c == '_')
            {
                return Err("paint() expects one registered identifier".into());
            }
            return Ok(Self::Image(name.to_owned()));
        }
        if s.starts_with("url(") {
            return url(s).map(Self::Image);
        }
        if let Ok(c) = color(s) {
            return Ok(Self::Color(c));
        }
        Gradient::parse(s).map(Self::Gradient)
    }
}

pub(crate) fn url(s: &str) -> Result<String, String> {
    let ("url", v) = function(s)? else {
        return Err(format!("expected url() in {s}"));
    };
    let path = v.trim_matches(['\'', '"']);
    if path.is_empty() {
        return Err("empty image URL".into());
    }
    Ok(path.into())
}
#[derive(Clone, Copy, Default)]
enum Fit {
    #[default]
    Fill,
    Contain,
    Cover,
    None,
    ScaleDown,
    Size([Length; 2]),
}
impl Fit {
    fn parse(v: &str) -> Result<Self, String> {
        match v {
            "fill" | "100% 100%" => Ok(Self::Fill),
            "contain" => Ok(Self::Contain),
            "cover" => Ok(Self::Cover),
            "none" | "auto" => Ok(Self::None),
            "scale-down" => Ok(Self::ScaleDown),
            _ => Err(format!("invalid image fit {v}")),
        }
    }
    fn draw(
        self,
        c: &mut Canvas,
        r: Rect,
        name: &str,
        path: &Path,
        pos: [Length; 2],
        repeat: [bool; 2],
    ) {
        let Some(id) = c.image(name) else { return };
        let Ok(size) = c.vg.image_size(id) else {
            return;
        };
        let (w, h) = (size.0 as f32, size.1 as f32);
        if w <= 0. || h <= 0. || r.w <= 0. || r.h <= 0. {
            return;
        }
        let (sx, sy) = (r.w / w, r.h / h);
        let factor = match self {
            Self::Fill | Self::None | Self::Size(_) => 1.,
            Self::Contain => sx.min(sy),
            Self::Cover => sx.max(sy),
            Self::ScaleDown => sx.min(sy).min(1.),
        };
        let (w, h) = if let Self::Size([x, y]) = self {
            (x.resolve(r.w), y.resolve(r.h))
        } else if matches!(self, Self::Fill) {
            (r.w, r.h)
        } else {
            (w * factor, h * factor)
        };
        let (x, y) = (r.x + pos[0].resolve(r.w - w), r.y + pos[1].resolve(r.h - h));
        if w <= 0. || h <= 0. {
            return;
        }
        let tile = |repeat: bool, origin: f32, start: f32, size: f32, length: f32| {
            if !repeat {
                return (origin, 1);
            }
            let origin = start - (start - origin).rem_euclid(size);
            let count = ((start + length - origin) / size).ceil().max(1.) as usize;
            (origin, count)
        };
        let (x, cols) = tile(repeat[0], x, r.x, w, r.w);
        let (y, rows) = tile(repeat[1], y, r.y, h, r.h);
        // Bound pathological subpixel repeats on large surfaces.
        if cols.saturating_mul(rows) > 16_384 {
            return;
        }
        for row in 0..rows {
            for col in 0..cols {
                let (x, y) = (x + col as f32 * w, y + row as f32 * h);
                c.vg.save();
                c.vg.intersect_scissor(x, y, w, h);
                c.vg.fill_path(path, &Paint::image(id, x, y, w, h, 0., 1.));
                c.vg.restore();
            }
        }
    }
}

#[derive(Default)]
pub(crate) struct Decoration {
    backgrounds: Vec<Background>,
    bg_blends: Vec<Option<femtovg::BlendMode>>,
    effects: effects::Effects,
    border: Border,
    image_border: Option<Box<slice::ImageBorder>>,
    outline: Option<Box<Border>>,
    outline_offset: f32,
    bg_repeat: [bool; 2],
    bg_padding: Vec<bool>,
    bg_clip_padding: Vec<bool>,
    box_shadows: Vec<Shadow>,
    text_shadows: Vec<Shadow>,
    object_fit: Fit,
    bg_fit: Fit,
    object_pos: Option<[Length; 2]>,
    bg_pos: Option<[Length; 2]>,
}
fn padding_box(v: &str) -> Result<bool, String> {
    match v {
        "padding-box" => Ok(true),
        "border-box" => Ok(false),
        _ => Err("expected border-box or padding-box".into()),
    }
}
impl Decoration {
    fn painting_box(&self, r: Rect, padding: bool) -> Rect {
        if !padding {
            return r;
        }
        let [t, right, b, l] = self.border.widths();
        Rect::new(
            r.x + l,
            r.y + t,
            (r.w - l - right).max(0.),
            (r.h - t - b).max(0.),
        )
    }
    pub fn empty(&self, r: Rect) -> bool {
        self.image_border.is_none()
            && self.backgrounds.is_empty()
            && self.box_shadows.is_empty()
            && !self.isolates()
            && self.outline.is_none()
            && self
                .border
                .uniform(r)
                .is_some_and(|(_, width, _)| width == 0.)
    }
    pub fn solid_box(&self, rect: Rect, fill: Color) -> Option<crate::paint::SolidBox> {
        if self.image_border.is_some()
            || !self.backgrounds.is_empty()
            || !self.box_shadows.is_empty()
            || self.isolates()
            || self.outline.is_some()
            || self.bg_clip_padding.first() == Some(&true)
        {
            return None;
        }
        let (radius, width, stroke) = self.border.uniform(rect)?;
        if fill.a <= 0. && width <= 0. {
            return None;
        }
        Some(crate::paint::SolidBox {
            rect,
            radius,
            fill,
            stroke,
            width,
        })
    }
    pub fn border_widths(&self) -> [f32; 4] {
        self.border.widths()
    }
    pub fn set(&mut self, key: &str, v: &str) -> Result<bool, String> {
        match key {
            "background-blend-mode" => {
                self.bg_blends = list(v)?
                    .into_iter()
                    .map(effects::blend)
                    .collect::<Result<_, _>>()?
            }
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
            "object-position" => self.object_pos = Some(position(v)?),
            "background-origin" => {
                self.bg_padding = list(v)?
                    .into_iter()
                    .map(padding_box)
                    .collect::<Result<_, _>>()?
            }
            "background-clip" => {
                self.bg_clip_padding = list(v)?
                    .into_iter()
                    .map(padding_box)
                    .collect::<Result<_, _>>()?
            }
            "background-position" => self.bg_pos = Some(position(v)?),
            "background-size" => {
                self.bg_fit = if let Ok(fit) = Fit::parse(v) {
                    fit
                } else {
                    let fields = parts(v)?;
                    let [x, y] = fields.as_slice() else {
                        return Err("expected two background lengths".into());
                    };
                    let lens = [Length::parse(x)?, Length::parse(y)?];
                    for l in lens {
                        non_negative(l.resolve(1.))?;
                    }
                    Fit::Size(lens)
                }
            }
            "background-repeat" => {
                self.bg_repeat = match v {
                    "repeat" | "repeat repeat" => [true, true],
                    "repeat-x" | "repeat no-repeat" => [true, false],
                    "repeat-y" | "no-repeat repeat" => [false, true],
                    "no-repeat" | "no-repeat no-repeat" => [false, false],
                    _ => return Err(format!("unsupported background repeat {v}")),
                }
            }
            "background-position-x" | "background-position-y" => {
                let i = usize::from(key.ends_with('y'));
                self.bg_pos.get_or_insert([Length::Fraction(0.); 2])[i] = position(v)?[i];
            }
            "outline-offset" => self.outline_offset = px(v)?,
            "outline" | "outline-color" | "outline-style" | "outline-width" => {
                let outline = self.outline.get_or_insert_with(Default::default);
                outline.set(&key.replacen("outline", "border", 1), v)?;
            }
            "object-fit" => self.object_fit = Fit::parse(v)?,
            "box-shadow" | "text-shadow" => {
                let shadows = if v == "none" {
                    vec![]
                } else {
                    list(v)?
                        .into_iter()
                        .map(|s| Shadow::parse(s, key == "box-shadow"))
                        .collect::<Result<_, _>>()?
                };
                if key == "text-shadow" {
                    self.text_shadows = shadows
                } else {
                    self.box_shadows = shadows
                }
            }
            _ if key.starts_with("border-image") => {
                return self
                    .image_border
                    .get_or_insert_with(Default::default)
                    .set(key, v);
            }
            _ if key.starts_with("border") => return self.border.set(key, v),
            _ => return self.effects.set(key, v),
        }
        Ok(true)
    }
    fn shape(&self, r: Rect) -> Path {
        let mut p = Path::new();
        corners::outline(&mut p, r, self.border.radii(r), self.border.shapes);
        p
    }
    pub fn image(&self, c: &mut Canvas, r: Rect, name: &str) {
        let [t, right, b, l] = self.border.widths();
        c.vg.save();
        c.vg.clip_path(&self.shape(r), FillRule::NonZero);
        let rect = Rect::new(r.x + l, r.y + t, r.w - l - right, r.h - t - b);
        let mut p = Path::new();
        p.rect(rect.x, rect.y, rect.w, rect.h);
        self.object_fit.draw(
            c,
            rect,
            name,
            &p,
            self.object_pos.unwrap_or([Length::Fraction(0.5); 2]),
            [false; 2],
        );
        c.vg.restore();
    }
    pub fn text_shadows(&self, c: &mut Canvas, r: Rect, text: &str, p: &Paint, align: Align) {
        for s in self.text_shadows.iter().rev() {
            let mut shadow = p.clone();
            shadow.set_color(s.ink);
            let mut pos = r;
            pos.x += s.x;
            pos.y += s.y;
            if s.blur > 0. {
                let sigma = s.blur * 0.5 * c.vg.transform().average_scale();
                let _ = c.vg.begin_layer(
                    &LayerEffects::new().with_filters(&[ImageFilter::gaussian_blur(sigma)]),
                );
            }
            c.text(pos, text, shadow, align);
            if s.blur > 0. {
                c.vg.end_layer();
            }
        }
    }
    pub fn colors(&self, ink: Color) -> crate::motion::PaintSample {
        crate::motion::PaintSample {
            ink,
            border: self.border.color(),
            shadow: match self.box_shadows.as_slice() {
                [s] => Some(*s),
                _ => None,
            },
        }
    }
    pub fn paint(
        &self,
        c: &mut Canvas,
        r: Rect,
        bg: Color,
        sample: Option<&crate::motion::PaintSample>,
    ) {
        if r.w <= 0. || r.h <= 0. {
            return;
        }
        let radii = self.border.radii(r);
        let shadows = if self.box_shadows.len() <= 1
            && let Some(shadow) = sample
        {
            shadow.shadow.as_slice()
        } else {
            &self.box_shadows
        };
        for shadow in shadows.iter().rev().filter(|s| !s.inset) {
            shadow.paint(c, r, radii, self.border.shapes)
        }
        if bg.a > 0. || !self.backgrounds.is_empty() {
            let blend = !self.backgrounds.is_empty() && self.bg_blends.iter().any(Option::is_some);
            if blend {
                let _ = c.vg.begin_layer(&LayerEffects::new());
            }
            // The color clips to the last image. Cycle shorter geometry
            // lists in CSS source order while painting back to front.
            let bottom = self.backgrounds.len().saturating_sub(1);
            let mut clip = effects::layer_value(&self.bg_clip_padding, bottom).unwrap_or(false);
            let mut path = self.shape(self.painting_box(r, clip));
            if bg.a > 0. {
                c.vg.fill_path(&path, &Paint::color(bg))
            }
            for (i, layer) in self.backgrounds.iter().enumerate().rev() {
                let layer_clip = effects::layer_value(&self.bg_clip_padding, i).unwrap_or(false);
                if layer_clip != clip {
                    clip = layer_clip;
                    path = self.shape(self.painting_box(r, clip));
                }
                let origin = self.painting_box(
                    r,
                    effects::layer_value(&self.bg_padding, i).unwrap_or(false),
                );
                let mode = if blend {
                    self.bg_blends[i % self.bg_blends.len()]
                } else {
                    None
                };
                if let Some(mode) = mode {
                    let _ = c.vg.begin_layer(&LayerEffects::new().with_blend(mode));
                }
                match layer {
                    Background::Color(value) => c.vg.fill_path(&path, &Paint::color(*value)),
                    Background::Gradient(g) => c.vg.fill_path(&path, &g.paint(origin)),
                    Background::Image(name) => self.bg_fit.draw(
                        c,
                        origin,
                        name,
                        &path,
                        self.bg_pos.unwrap_or([Length::Fraction(0.); 2]),
                        self.bg_repeat,
                    ),
                }
                if mode.is_some() {
                    c.vg.end_layer();
                }
            }
            if blend {
                c.vg.end_layer();
            }
        }
        for shadow in shadows.iter().rev().filter(|s| s.inset) {
            shadow.paint(c, r, radii, self.border.shapes)
        }
        if !self
            .image_border
            .as_ref()
            .is_some_and(|img| img.paint(c, r, self.border.widths()))
        {
            self.border.draw_tinted(c, r, sample.and_then(|v| v.border));
        }
        if let Some(outline) = &self.outline {
            let outside = r.inset(-self.outline_offset - outline.widths()[0]);
            if outside.w > 0. && outside.h > 0. {
                outline.draw(c, outside)
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn object_positions_use_remaining_space() {
        let p = position("bottom right").unwrap();
        assert_eq!(p[0].resolve(-40.), -40.);
        assert_eq!(p[1].resolve(20.), 20.);
        let p = position("left").unwrap();
        assert_eq!(p[1].resolve(20.), 10.);
        assert!(position("left right").is_err());
    }
    #[test]
    fn shadow_layers_and_assets() {
        let mut d = Decoration::default();
        d.set(
            "box-shadow",
            "0 3px 4px -1px #00000080, inset 0 1px #ffffff",
        )
        .unwrap();
        assert_eq!(d.box_shadows.len(), 2);
        assert!(d.box_shadows[1].inset);
        assert!(d.set("text-shadow", "1px 1px -1px #000000").is_err());
        d.set("background-image", r#"url("art, main")"#).unwrap();
        assert!(matches!(&d.backgrounds[0],Background::Image(s) if s=="art, main"));
    }
}
