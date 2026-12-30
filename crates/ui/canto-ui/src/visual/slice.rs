//! Nine-slice painting for registered image assets. Scale the source image
//! into each destination cell and scissor to that cell's extent.
use super::{Canvas, Length, Paint, Rect, border::quad, non_negative, number, parts, px, url};

#[derive(Clone, Copy)]
enum Width {
    Factor(f32),
    Value(Length),
    Auto,
}
#[derive(Clone, Copy, PartialEq, Debug, Default)]
enum Repeat {
    #[default]
    Stretch,
    Tile,
    Round,
    Space,
}
impl Repeat {
    fn parse(v: &str) -> Result<Self, String> {
        match v {
            "stretch" => Ok(Self::Stretch),
            "repeat" => Ok(Self::Tile),
            "round" => Ok(Self::Round),
            "space" => Ok(Self::Space),
            _ => Err(format!("invalid edge repeat {v}")),
        }
    }
    fn tiles(self, span: f32, unit: f32) -> (f32, f32, usize) {
        if unit <= 0. || span <= 0. {
            return (0., 0., 0);
        }
        let ratio = span / unit;
        match self {
            Self::Stretch => (span, 0., 1),
            Self::Tile => (unit, 0., ratio.ceil() as usize),
            Self::Round => {
                let n = ratio.round().max(1.);
                (span / n, 0., n as usize)
            }
            Self::Space => {
                let n = ratio.floor();
                (unit, (span - unit * n) / (n + 1.), n as usize)
            }
        }
    }
}
pub(super) struct ImageBorder {
    source: Option<String>,
    slices: [Length; 4],
    fill: bool,
    width: [Width; 4],
    outset: [Width; 4],
    repeat: [Repeat; 2],
}
impl Default for ImageBorder {
    fn default() -> Self {
        Self {
            source: None,
            slices: [Length::Fraction(1.); 4],
            fill: false,
            width: [Width::Factor(1.); 4],
            outset: [Width::Factor(0.); 4],
            repeat: [Repeat::Stretch; 2],
        }
    }
}

fn lengths(value: &str, width: bool) -> Result<[Width; 4], String> {
    let mut values = vec![];
    for s in value.split_whitespace() {
        values.push(if s == "auto" && width {
            Width::Auto
        } else if let Some(pct) = s.strip_suffix('%').filter(|_| width) {
            Width::Value(Length::Fraction(non_negative(number(pct)?)? / 100.))
        } else if s.ends_with("px") {
            Width::Value(Length::Px(non_negative(px(s)?)?))
        } else {
            Width::Factor(non_negative(number(s)?)?)
        })
    }
    quad(&values)
}

fn splits(span: f32, first: f32, last: f32) -> [f32; 4] {
    let k = if first + last > span {
        span / (first + last)
    } else {
        1.
    };
    [0., first * k, span - last * k, span]
}
impl ImageBorder {
    pub fn set(&mut self, key: &str, v: &str) -> Result<bool, String> {
        match key {
            "border-image-source" => self.source = if v == "none" { None } else { Some(url(v)?) },
            "border-image-slice" => {
                let mut values = vec![];
                self.fill = false;
                for s in v.split_whitespace() {
                    if s == "fill" && !self.fill {
                        self.fill = true
                    } else if let Some(pct) = s.strip_suffix('%') {
                        values.push(Length::Fraction(non_negative(number(pct)?)? / 100.))
                    } else {
                        values.push(Length::Px(non_negative(number(s)?)?))
                    }
                }
                self.slices = quad(&values)?;
            }
            "border-image-width" => self.width = lengths(v, true)?,
            "border-image-outset" => self.outset = lengths(v, false)?,
            "border-image-repeat" => {
                self.repeat = match parts(v)?.as_slice() {
                    [a] => [Repeat::parse(a)?; 2],
                    [a, b] => [Repeat::parse(a)?, Repeat::parse(b)?],
                    _ => return Err("expected one or two border-image-repeat values".into()),
                }
            }
            "border-image" => {
                *self = Self::default();
                // Source, repeat and the slice/width/outset group may appear
                // in any order. Consume each group once without splitting URLs.
                let fields = parts(v)?;
                let (mut source, mut repeat, mut slices) = (false, false, false);
                let mut rest = fields.as_slice();
                let mut sizes = String::new();
                let image = |s: &str| s.starts_with("url(") || s == "none";
                if rest.is_empty() {
                    return Err("missing border image".into());
                }
                while let Some((&field, tail)) = rest.split_first() {
                    if image(field) {
                        if source {
                            return Err("duplicate border image source".into());
                        }
                        source = true;
                        self.set("border-image-source", field)?;
                        rest = tail;
                    } else if Repeat::parse(field).is_ok() {
                        if repeat {
                            return Err("duplicate border image repeat".into());
                        }
                        repeat = true;
                        let n = if tail.first().is_some_and(|x| Repeat::parse(x).is_ok()) {
                            2
                        } else {
                            1
                        };
                        self.set("border-image-repeat", &rest[..n].join(" "))?;
                        rest = &rest[n..];
                    } else {
                        if slices {
                            return Err("split border image dimensions".into());
                        }
                        slices = true;
                        let n = rest
                            .iter()
                            .position(|s| image(s) || Repeat::parse(s).is_ok())
                            .unwrap_or(rest.len());
                        sizes = rest[..n].join(" ");
                        rest = &rest[n..];
                    }
                }
                if !sizes.is_empty() {
                    let mut groups = sizes.split('/').map(str::trim);
                    self.set("border-image-slice", groups.next().unwrap())?;
                    if let Some(width) = groups.next() {
                        let outset = groups.next();
                        if width.is_empty() && outset.is_none() {
                            return Err("missing border image width".into());
                        }
                        if !width.is_empty() {
                            self.set("border-image-width", width)?;
                        }
                        if let Some(o) = outset {
                            self.set("border-image-outset", o)?;
                        }
                    }
                    if groups.next().is_some() {
                        return Err("too many border-image groups".into());
                    }
                }
            }
            _ => return Ok(false),
        }
        Ok(true)
    }
    pub fn paint(&self, c: &mut Canvas, r: Rect, border: [f32; 4]) -> bool {
        let Some(id) = self.source.as_ref().and_then(|s| c.image(s)) else {
            return false;
        };
        let Ok((w, h)) = c.vg.image_size(id) else {
            return false;
        };
        let (w, h) = (w as f32, h as f32);
        let slices: [f32; 4] =
            std::array::from_fn(|i| self.slices[i].resolve(if i % 2 == 0 { h } else { w }));
        let dist = |values: [Width; 4], width: f32, height: f32| -> [f32; 4] {
            std::array::from_fn(|i| match values[i] {
                Width::Factor(n) => border[i] * n,
                Width::Value(n) => n.resolve(if i % 2 == 0 { height } else { width }),
                Width::Auto => slices[i],
            })
        };
        let [t, rhs, b, l] = dist(self.outset, r.w, r.h);
        let area = Rect::new(r.x - l, r.y - t, r.w + l + rhs, r.h + t + b);
        let [t, rhs, b, l] = dist(self.width, area.w, area.h);
        let sx = splits(w, slices[3], slices[1]);
        let sy = splits(h, slices[0], slices[2]);
        let dx = splits(area.w, l, rhs);
        let dy = splits(area.h, t, b);
        for j in 0..3 {
            for i in 0..3 {
                if i == 1 && j == 1 && !self.fill {
                    continue;
                }
                let sw = sx[i + 1] - sx[i];
                let sh = sy[j + 1] - sy[j];
                let dw = dx[i + 1] - dx[i];
                let dh = dy[j + 1] - dy[j];
                if sw <= 0. || sh <= 0. || dw <= 0. || dh <= 0. {
                    continue;
                }
                let (x, y) = (area.x + dx[i], area.y + dy[j]);
                let (tw, gx, nx) = if i == 1 && j != 1 {
                    self.repeat[0].tiles(dw, sw * dh / sh)
                } else {
                    (dw, 0., 1)
                };
                let (th, gy, ny) = if j == 1 && i != 1 {
                    self.repeat[1].tiles(dh, sh * dw / sw)
                } else {
                    (dh, 0., 1)
                };
                if nx.max(ny) > 4096 {
                    continue;
                }
                let (fx, fy) = (tw / sw, th / sh);
                c.vg.save();
                c.vg.intersect_scissor(x, y, dw, dh);
                for row in 0..ny {
                    for col in 0..nx {
                        let tx = x + gx + (tw + gx) * col as f32;
                        let ty = y + gy + (th + gy) * row as f32;
                        c.rect(
                            Rect::new(tx, ty, tw, th),
                            0.,
                            &Paint::image(
                                id,
                                tx - sx[i] * fx,
                                ty - sy[j] * fy,
                                w * fx,
                                h * fy,
                                0.,
                                1.,
                            )
                            .with_anti_alias(false),
                        );
                    }
                }
                c.vg.restore();
            }
        }
        true
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn parse_image_edges_and_fit_small_destinations() {
        let mut border = ImageBorder::default();
        border
            .set(
                "border-image",
                "url('frame') 4 6 fill / 4px 10% / 2 round space",
            )
            .unwrap();
        assert_eq!(border.source.as_deref(), Some("frame"));
        assert!(border.fill);
        assert_eq!(border.repeat, [Repeat::Round, Repeat::Space]);
        assert_eq!(Repeat::Round.tiles(20., 6.).2, 3);
        assert_eq!(splits(10., 14., 6.), [0., 7., 7., 10.]);
        assert!(border.set("border-image-slice", "-2").is_err());
        let mut d = crate::visual::Decoration::default();
        d.set("border-image-source", "url('frame')").unwrap();
        let r = Rect::new(0., 0., 40., 40.);
        assert!(!d.empty(r));
        assert!(d.solid_box(r, crate::paint::Color::white()).is_none());
    }
}
