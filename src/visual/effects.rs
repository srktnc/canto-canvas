use super::*;
use femtovg::{BlendMode, MaskKind};

#[derive(Default)]
pub(super) struct Effects {
    clip: Option<Clip>,
    clip_rule: FillRule,
    backdrop: f32,
    blend: Option<BlendMode>,
    isolated: bool,
    masks: Vec<String>,
    intersect: bool,
    mask_pos: Option<[Length; 2]>,
    mask_size: Option<[Length; 2]>,
    mask_padding: bool,
    mask_clip_padding: Option<bool>,
    luminance: bool,
    filters: Vec<Pass>,
}

// Split filter chains only around drop shadows so adjacent color transforms can
// be fused by the renderer, without reordering drop-shadow() and blur().
#[derive(Default)]
struct Pass {
    filters: Vec<ImageFilter>,
    cast: Option<Shadow>,
}

fn ratio(s: &str) -> Result<f32, String> {
    if let Some(n) = s.strip_suffix('%') {
        non_negative(number(n)? / 100.)
    } else {
        non_negative(number(s)?)
    }
}
fn filter_chain(s: &str) -> Result<Vec<Pass>, String> {
    with_filters(s, &Filters::default(), true)
}
fn with_filters(s: &str, filters: &Filters, linear: bool) -> Result<Vec<Pass>, String> {
    if s == "none" {
        return Ok(vec![]);
    }
    let mut passes = vec![];
    let mut pass = Pass::default();
    for part in parts(s)? {
        let (name, arg) = function(part)?;
        let filter = match name {
            "url" => {
                let primitives = filters.lookup(&url(part)?)?;
                if linear {
                    pass.filters.push(ImageFilter::SrgbToLinearRgb)
                }
                pass.filters.extend_from_slice(primitives);
                if linear {
                    pass.filters.push(ImageFilter::LinearRgbToSrgb)
                }
                continue;
            }
            "blur" => ImageFilter::gaussian_blur(non_negative(px(arg)?)?),
            "brightness" => ImageFilter::brightness(ratio(arg)?),
            "contrast" => ImageFilter::contrast(ratio(arg)?),
            "saturate" => ImageFilter::saturate(ratio(arg)?),
            "grayscale" => ImageFilter::grayscale(ratio(arg)?.min(1.)),
            "sepia" => ImageFilter::sepia(ratio(arg)?.min(1.)),
            "hue-rotate" => ImageFilter::hue_rotate(angle(arg)?),
            "invert" => ImageFilter::invert(ratio(arg)?.min(1.)),
            "opacity" => ImageFilter::opacity(ratio(arg)?.min(1.)),
            "drop-shadow" => {
                pass.cast = Some(Shadow::parse(arg, false)?);
                passes.push(std::mem::take(&mut pass));
                continue;
            }
            _ => return Err(format!("unsupported filter {name}")),
        };
        pass.filters.push(filter);
    }
    if !pass.filters.is_empty() {
        passes.push(pass)
    }
    if passes.is_empty() {
        return Err("empty filter".into());
    }
    Ok(passes)
}
pub(super) fn blend(v: &str) -> Result<Option<BlendMode>, String> {
    Ok(Some(match v {
        "normal" => return Ok(None),
        "multiply" => BlendMode::Multiply,
        "screen" => BlendMode::Screen,
        "overlay" => BlendMode::Overlay,
        "darken" => BlendMode::Darken,
        "lighten" => BlendMode::Lighten,
        "color-dodge" => BlendMode::ColorDodge,
        "color-burn" => BlendMode::ColorBurn,
        "hard-light" => BlendMode::HardLight,
        "soft-light" => BlendMode::SoftLight,
        "difference" => BlendMode::Difference,
        "exclusion" => BlendMode::Exclusion,
        "hue" => BlendMode::Hue,
        "saturation" => BlendMode::Saturation,
        "color" => BlendMode::Color,
        "luminosity" => BlendMode::Luminosity,
        "plus-lighter" => BlendMode::PlusLighter,
        _ => return Err(format!("unknown blend mode {v}")),
    }))
}

enum Clip {
    Svg(kurbo::BezPath),
    Rect([Length; 4]),
    Circle(Length, [Length; 2]),
    Ellipse([Length; 2], [Length; 2]),
    Inset([Length; 4], Length),
    Polygon(Vec<[Length; 2]>),
}
fn point(v: &str) -> Result<[Length; 2], String> {
    let fields = parts(v)?;
    let [x, y] = fields.as_slice() else {
        return Err(format!("expected two coordinates in {v}"));
    };
    Ok([Length::parse(x)?, Length::parse(y)?])
}
impl Clip {
    fn parse(s: &str) -> Result<Self, String> {
        let (kind, args) = function(s)?;
        match kind {
            "path" => {
                let mut input = Parser::new(args);
                let data = input
                    .expect_string()
                    .map_err(|_| "expected quoted SVG path")?;
                Ok(Self::Svg(
                    kurbo::BezPath::from_svg(data).map_err(|_| "invalid SVG clip path")?,
                ))
            }
            "rect" => {
                let mut items = list(args)?;
                if items.len() == 1 {
                    items = parts(args)?;
                }
                let [t, b, c, d] = items.as_slice() else {
                    return Err("rect needs four lengths".into());
                };
                let len = |v: &str, default| {
                    if v == "auto" {
                        Ok(Length::Fraction(default))
                    } else {
                        Length::parse(v)
                    }
                };
                Ok(Self::Rect([
                    len(t, 0.)?,
                    len(b, 1.)?,
                    len(c, 1.)?,
                    len(d, 0.)?,
                ]))
            }
            "circle" | "ellipse" => {
                let (size, position) = args.split_once(" at ").unwrap_or((args, "50% 50%"));
                let center = super::position(position)?;
                if kind == "circle" {
                    Ok(Self::Circle(Length::parse(size)?, center))
                } else {
                    Ok(Self::Ellipse(point(size)?, center))
                }
            }
            "inset" => {
                let (edges, radius) = args.split_once(" round ").unwrap_or((args, "0"));
                let lens = parts(edges)?
                    .into_iter()
                    .map(Length::parse)
                    .collect::<Result<Vec<_>, _>>()?;
                Ok(Self::Inset(border::quad(&lens)?, Length::parse(radius)?))
            }
            "polygon" => {
                let points = list(args)?
                    .into_iter()
                    .map(point)
                    .collect::<Result<Vec<_>, _>>()?;
                if points.len() < 3 {
                    return Err("polygon needs at least 3 points".into());
                }
                Ok(Self::Polygon(points))
            }
            _ => Err(format!("unknown clip-path {s}")),
        }
    }
    fn path(&self, r: Rect) -> Path {
        let mut path = Path::new();
        let at = |pt: &[Length; 2]| (r.x + pt[0].resolve(r.w), r.y + pt[1].resolve(r.h));
        match self {
            Self::Svg(curve) => return crate::style::svg_path(curve, r),
            Self::Rect([top, right, bottom, left]) => {
                let x = left.resolve(r.w);
                let y = top.resolve(r.h);
                path.rect(
                    r.x + x,
                    r.y + y,
                    (right.resolve(r.w) - x).max(0.),
                    (bottom.resolve(r.h) - y).max(0.),
                )
            }
            Self::Circle(radius, center) => {
                let (x, y) = at(center);
                path.circle(
                    x,
                    y,
                    radius
                        .resolve(r.w.hypot(r.h) / std::f32::consts::SQRT_2)
                        .max(0.),
                );
            }
            Self::Ellipse(size, center) => {
                let (x, y) = at(center);
                path.ellipse(
                    x,
                    y,
                    size[0].resolve(r.w).max(0.),
                    size[1].resolve(r.h).max(0.),
                );
            }
            Self::Inset([top, right, bottom, left], radius) => {
                let (x, y) = (left.resolve(r.w), top.resolve(r.h));
                let w = (r.w - x - right.resolve(r.w)).max(0.);
                let h = (r.h - y - bottom.resolve(r.h)).max(0.);
                path.rounded_rect(r.x + x, r.y + y, w, h, radius.resolve(w.min(h)));
            }
            Self::Polygon(points) => {
                for (i, p) in points.iter().enumerate() {
                    let (x, y) = at(p);
                    if i == 0 {
                        path.move_to(x, y)
                    } else {
                        path.line_to(x, y)
                    }
                }
                path.close();
            }
        }
        path
    }
}

impl Effects {
    pub fn set(&mut self, key: &str, v: &str) -> Result<bool, String> {
        match key {
            "filter" => self.filters = filter_chain(v)?,
            "backdrop-filter" => {
                self.backdrop = if v == "none" {
                    0.
                } else {
                    let ("blur", arg) = function(v)? else {
                        return Err("backdrop supports blur() only".into());
                    };
                    non_negative(px(arg)?)?
                }
            }
            "mask-image" | "mask" => {
                self.masks = if v == "none" {
                    vec![]
                } else {
                    list(v)?.into_iter().map(url).collect::<Result<_, _>>()?
                };
                if self.masks.len() > 8 {
                    return Err("at most eight mask layers".into());
                }
            }
            "mask-composite" => {
                self.intersect = match v {
                    "intersect" => true,
                    "add" => false,
                    _ => return Err(format!("unsupported mask composition {v}")),
                }
            }
            "mask-origin" => self.mask_padding = padding_box(v)?,
            "mask-clip" => self.mask_clip_padding = Some(padding_box(v)?),
            "mask-position" => self.mask_pos = Some(position(v)?),
            "mask-size" => {
                let size = point(v)?;
                for l in size {
                    non_negative(l.resolve(1.))?;
                }
                self.mask_size = Some(size);
            }
            "mask-mode" => {
                self.luminance = match v {
                    "alpha" => false,
                    "luminance" => true,
                    _ => return Err(format!("unsupported mask mode {v}")),
                }
            }
            "isolation" => {
                self.isolated = match v {
                    "auto" => false,
                    "isolate" => true,
                    _ => return Err(format!("unsupported isolation {v}")),
                }
            }
            "mix-blend-mode" => self.blend = blend(v)?,
            "clip-rule" => {
                self.clip_rule = match v {
                    "evenodd" => FillRule::EvenOdd,
                    "nonzero" => FillRule::NonZero,
                    _ => return Err(format!("invalid clip rule {v}")),
                }
            }
            "clip" => {
                self.clip = if v == "auto" {
                    None
                } else if v.starts_with("rect(") {
                    Some(Clip::parse(v)?)
                } else {
                    return Err("clip expects rect() or auto".into());
                }
            }
            "clip-path" => {
                self.clip = if v == "none" {
                    None
                } else {
                    Some(Clip::parse(v)?)
                }
            }
            _ => return Ok(false),
        }
        Ok(true)
    }
    fn group(&self) -> bool {
        self.isolated || self.blend.is_some() || !self.masks.is_empty()
    }
}
impl Decoration {
    pub fn validate_masks(&self) -> Result<(), String> {
        if self.effects.masks.len() > 1 && !self.effects.intersect {
            return Err("multiple mask layers require mask-composite: intersect".into());
        }
        Ok(())
    }
    pub fn set_filter(&mut self, s: &str, library: &Filters, linear: bool) -> Result<(), String> {
        self.effects.filters = with_filters(s, library, linear)?;
        Ok(())
    }
    pub fn isolates(&self) -> bool {
        let fx = &self.effects;
        fx.clip.is_some() || fx.backdrop != 0. || fx.group() || !fx.filters.is_empty()
    }
    /// Caller saves state before begin() and restores it after end().
    pub fn begin(&self, c: &mut Canvas, r: Rect) {
        let fx = &self.effects;
        if let Some(clip) = &fx.clip {
            c.vg.clip_path(&clip.path(r), fx.clip_rule)
        }
        if fx.backdrop > 0. {
            // No readable backdrop while a different ancestor capture is open.
            // In this case use the authored translucent fill alone.
            let _ =
                c.vg.blur_path(&self.shape(r), FillRule::NonZero, fx.backdrop);
        }
        // Nest alpha captures. Multiplying their coverage implements intersection.
        for i in 0..fx.masks.len().max(usize::from(fx.group())) {
            let mut effects = LayerEffects::new();
            if i == 0
                && let Some(blend) = fx.blend
            {
                effects = effects.with_blend(blend)
            }
            if let Some(name) = fx.masks.get(i) {
                if let Some(padding) = fx.mask_clip_padding {
                    let clip = self.painting_box(r, padding);
                    c.vg.intersect_scissor(clip.x, clip.y, clip.w, clip.h);
                }
                if let Some(id) = c.image(name) {
                    let origin = self.painting_box(r, fx.mask_padding);
                    let [w, h] = fx.mask_size.unwrap_or([Length::Fraction(1.); 2]);
                    let (w, h) = (w.resolve(origin.w), h.resolve(origin.h));
                    let [x, y] = fx.mask_pos.unwrap_or([Length::Fraction(0.); 2]);
                    let r = Rect::new(
                        origin.x + x.resolve(origin.w - w),
                        origin.y + y.resolve(origin.h - h),
                        w,
                        h,
                    );
                    let m = c.vg.transform();
                    let (x, y) = m.transform_point(r.x, r.y);
                    let (right, bottom) = m.transform_point(r.x + r.w, r.y + r.h);
                    let kind = if fx.luminance {
                        MaskKind::Luminance
                    } else {
                        MaskKind::Alpha
                    };
                    effects = effects.with_mask(
                        id,
                        kind,
                        x.min(right),
                        y.min(bottom),
                        (right - x).abs(),
                        (bottom - y).abs(),
                    );
                } else {
                    effects = effects.with_opacity(0.)
                }
            }
            let _ = c.vg.begin_layer(&effects);
        }
        for pass in fx.filters.iter().rev() {
            let transform = c.vg.transform();
            let scale = transform.average_scale();
            if let Some(shadow) = pass.cast {
                let [a, b, cx, d, _, _] = transform.0;
                c.vg.set_shadow_offset(a * shadow.x + cx * shadow.y, b * shadow.x + d * shadow.y);
                c.vg.set_shadow_blur(shadow.blur * 2. * scale);
                c.vg.set_shadow_color(shadow.ink);
            }
            let filters = pass
                .filters
                .iter()
                .map(|&filter| match filter {
                    ImageFilter::GaussianBlur { sigma_x, sigma_y } => ImageFilter::GaussianBlur {
                        sigma_x: sigma_x * scale,
                        sigma_y: sigma_y * scale,
                    },
                    ImageFilter::Offset { dx, dy } => ImageFilter::Offset {
                        dx: dx * scale,
                        dy: dy * scale,
                    },
                    ImageFilter::Morphology {
                        radius_x,
                        radius_y,
                        operator,
                    } => ImageFilter::Morphology {
                        radius_x: (radius_x * scale).min(512.),
                        radius_y: (radius_y * scale).min(512.),
                        operator,
                    },
                    ImageFilter::Turbulence {
                        base_frequency,
                        num_octaves,
                        seed,
                        stitch_tiles,
                        kind,
                        ..
                    } => ImageFilter::Turbulence {
                        base_frequency,
                        num_octaves,
                        seed,
                        stitch_tiles,
                        kind,
                        transform,
                    },
                    other => other,
                })
                .collect::<Vec<_>>();
            let _ =
                c.vg.begin_layer(&LayerEffects::new().with_filters(&filters));
        }
    }
    pub fn end(&self, c: &mut Canvas) {
        let count = self.effects.filters.len()
            + self
                .effects
                .masks
                .len()
                .max(usize::from(self.effects.group()));
        for _ in 0..count {
            c.vg.end_layer();
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn chain_order_and_validation() {
        let passes = filter_chain(
            "brightness(130%) blur(4px) drop-shadow(1px 3px 6px #00000060) hue-rotate(90deg)",
        )
        .unwrap();
        assert_eq!(passes.len(), 2);
        assert_eq!(passes[0].filters.len(), 2);
        assert_eq!(passes[0].cast.unwrap().blur, 6.);
        assert_eq!(passes[1].filters.len(), 1);
        assert!(filter_chain("blur(-2px)").is_err());
        assert!(filter_chain("unsupported(1)").is_err());
    }
    #[test]
    fn shape_validation() {
        for v in [
            "polygon(0 0, 100% 0%, 50% 100%)",
            "circle(40% at 50% 50%)",
            "ellipse(40px 30px)",
            "inset(0 4px round 6px)",
        ] {
            let clip = Clip::parse(v).unwrap();
            clip.path(Rect::new(0., 0., 100., 50.));
        }
        assert!(Clip::parse("polygon(0 0, 1px 2px)").is_err());
    }
}
