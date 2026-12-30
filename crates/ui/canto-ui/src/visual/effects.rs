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
    subtract: bool,
    mask_pos: Vec<[Length; 2]>,
    mask_size: Vec<MaskSize>,
    mask_padding: Vec<bool>,
    mask_clip_padding: Vec<Option<bool>>,
    luminance: Vec<bool>,
    filters: Vec<Pass>,
}

#[derive(Clone, Copy)]
enum MaskSize {
    Fit(bool),
    Axes([Option<Length>; 2]),
}
impl MaskSize {
    fn parse(v: &str) -> Result<Self, String> {
        if matches!(v, "contain" | "cover") {
            return Ok(Self::Fit(v == "cover"));
        }
        let fields = parts(v)?;
        let (x, y) = match fields.as_slice() {
            [x] => (*x, "auto"),
            [x, y] => (*x, *y),
            _ => return Err("expected one or two mask lengths".into()),
        };
        let axis = |a: &str| -> Result<Option<Length>, String> {
            if a == "auto" {
                return Ok(None);
            }
            let value = Length::parse(a)?;
            non_negative(value.resolve(1.))?;
            Ok(Some(value))
        };
        Ok(Self::Axes([axis(x)?, axis(y)?]))
    }
    fn resolve(self, r: Rect, (w, h): (usize, usize)) -> (f32, f32) {
        let (w, h) = (w.max(1) as f32, h.max(1) as f32);
        match self {
            Self::Fit(cover) => {
                let x = r.w / w;
                let y = r.h / h;
                let factor = if cover { x.max(y) } else { x.min(y) };
                (w * factor, h * factor)
            }
            Self::Axes([x, y]) => match (x.map(|v| v.resolve(r.w)), y.map(|v| v.resolve(r.h))) {
                (None, None) => (w, h),
                (Some(x), Some(y)) => (x, y),
                (Some(x), None) => (x, x * h / w),
                (None, Some(y)) => (y * w / h, y),
            },
        }
    }
}
pub(super) fn layer_value<T: Copy>(values: &[T], i: usize) -> Option<T> {
    if values.is_empty() {
        None
    } else {
        Some(values[i % values.len()])
    }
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
    let mut previous_blur = false;
    for part in parts(s)? {
        let (name, arg) = function(part)?;
        let fuse = previous_blur && name == "blur";
        previous_blur = name == "blur";
        let arg = match (name, arg) {
            ("blur", "") => "0",
            ("hue-rotate", "") => "0",
            (
                "brightness" | "contrast" | "saturate" | "grayscale" | "sepia" | "invert"
                | "opacity",
                "",
            ) => "1",
            _ => arg,
        };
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
            "blur" => {
                let radius = non_negative(px(arg)?)?;
                // Gaussian variances add. Preserve order across all other effects.
                if fuse
                    && let Some(ImageFilter::GaussianBlur { sigma_x, sigma_y }) =
                        pass.filters.last_mut()
                {
                    let combined = non_negative(sigma_x.hypot(radius))?;
                    *sigma_x = combined;
                    *sigma_y = combined;
                    continue;
                }
                ImageFilter::gaussian_blur(radius)
            }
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
    Polygon(Vec<[Length; 2]>, Option<FillRule>),
    Xywh([Length; 4], Length),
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
            "xywh" => {
                let (args, round) = args.split_once(" round ").unwrap_or((args, "0"));
                let parts = parts(args)?;
                let [x, y, w, h] = parts.as_slice() else {
                    return Err("xywh requires four lengths".into());
                };
                let (w, h, radius) = (Length::parse(w)?, Length::parse(h)?, Length::parse(round)?);
                for v in [w, h, radius] {
                    non_negative(v.resolve(1.))?;
                }
                Ok(Self::Xywh(
                    [Length::parse(x)?, Length::parse(y)?, w, h],
                    radius,
                ))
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
                let mut points = list(args)?;
                let rule = match points.first() {
                    Some(&"evenodd") => Some(FillRule::EvenOdd),
                    Some(&"nonzero") => Some(FillRule::NonZero),
                    _ => None,
                };
                if rule.is_some() {
                    points.remove(0);
                }
                let points = points
                    .into_iter()
                    .map(point)
                    .collect::<Result<Vec<_>, _>>()?;
                if points.len() < 3 {
                    return Err("polygon needs at least 3 points".into());
                }
                Ok(Self::Polygon(points, rule))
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
            Self::Xywh([x, y, width, height], radius) => {
                let (w, h) = (width.resolve(r.w), height.resolve(r.h));
                path.rounded_rect(
                    r.x + x.resolve(r.w),
                    r.y + y.resolve(r.h),
                    w,
                    h,
                    radius.resolve(w.min(h)),
                );
            }
            Self::Inset([top, right, bottom, left], radius) => {
                let (x, y) = (left.resolve(r.w), top.resolve(r.h));
                let w = (r.w - x - right.resolve(r.w)).max(0.);
                let h = (r.h - y - bottom.resolve(r.h)).max(0.);
                path.rounded_rect(r.x + x, r.y + y, w, h, radius.resolve(w.min(h)));
            }
            Self::Polygon(points, _) => {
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
                    let chain = filter_chain(v)?;
                    match chain.as_slice() {
                        [pass] if pass.cast.is_none() => match pass.filters.as_slice() {
                            [ImageFilter::GaussianBlur { sigma_x, .. }] => *sigma_x,
                            _ => return Err("expected backdrop blur functions".into()),
                        },
                        _ => return Err("expected backdrop blur functions".into()),
                    }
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
                self.subtract = v == "subtract";
                self.intersect = match v {
                    "intersect" => true,
                    "subtract" | "add" => false,
                    _ => return Err(format!("unsupported mask composition {v}")),
                }
            }
            "mask-origin" => {
                self.mask_padding = list(v)?
                    .into_iter()
                    .map(padding_box)
                    .collect::<Result<_, _>>()?
            }
            "mask-clip" => {
                self.mask_clip_padding = list(v)?
                    .into_iter()
                    .map(|v| {
                        if v == "no-clip" {
                            Ok(None)
                        } else {
                            padding_box(v).map(Some)
                        }
                    })
                    .collect::<Result<_, _>>()?
            }
            "mask-position" => {
                self.mask_pos = list(v)?
                    .into_iter()
                    .map(position)
                    .collect::<Result<_, _>>()?
            }
            "mask-size" => {
                self.mask_size = list(v)?
                    .into_iter()
                    .map(MaskSize::parse)
                    .collect::<Result<_, _>>()?
            }
            "mask-mode" => {
                self.luminance = list(v)?
                    .into_iter()
                    .map(|mode| match mode {
                        "alpha" | "match-source" => Ok(false),
                        "luminance" => Ok(true),
                        _ => Err(format!("unsupported mask mode {mode}")),
                    })
                    .collect::<Result<_, _>>()?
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
    fn layers(&self) -> usize {
        if self.subtract && self.masks.len() == 2 {
            1
        } else {
            self.masks.len().max(usize::from(self.group()))
        }
    }
    fn group(&self) -> bool {
        self.isolated || self.blend.is_some() || !self.masks.is_empty()
    }
}
impl Decoration {
    pub fn validate_masks(&self) -> Result<(), String> {
        if self.effects.subtract
            && self.effects.masks.len() == 2
            && !layer_value(&self.effects.luminance, 1).unwrap_or(false)
        {
            return Ok(());
        }
        if self.effects.masks.len() > 1 && !self.effects.intersect {
            return Err(
                "multiple masks need intersect or subtract with a second alpha mask".into(),
            );
        }
        Ok(())
    }
    pub fn set_filter(&mut self, s: &str, library: &Filters, linear: bool) -> Result<(), String> {
        self.effects.filters = with_filters(s, library, linear)?;
        Ok(())
    }
    /// Registered textures may change without CSS or element revisions.
    pub(crate) fn samples_images(&self) -> bool {
        self.image_border.is_some()
            || !self.effects.masks.is_empty()
            || self
                .backgrounds
                .iter()
                .any(|b| matches!(b, Background::Image(_)))
    }
    pub fn isolates(&self) -> bool {
        let fx = &self.effects;
        fx.clip.is_some() || fx.backdrop != 0. || fx.group() || !fx.filters.is_empty()
    }
    /// Caller saves state before begin() and restores it after end().
    pub fn begin(&self, c: &mut Canvas, r: Rect) {
        let fx = &self.effects;
        if let Some(clip) = &fx.clip {
            let rule = match clip {
                Clip::Polygon(_, Some(rule)) => *rule,
                _ => fx.clip_rule,
            };
            c.vg.clip_path(&clip.path(r), rule)
        }
        if fx.backdrop > 0. {
            // No readable backdrop while a different ancestor capture is open.
            // In this case use the authored translucent fill alone.
            let _ =
                c.vg.blur_path(&self.shape(r), FillRule::NonZero, fx.backdrop);
        }
        // Nest alpha captures. Multiplying their coverage implements intersection.
        for i in 0..fx.layers() {
            let mut effects = LayerEffects::new();
            if i == 0
                && let Some(blend) = fx.blend
            {
                effects = effects.with_blend(blend)
            }
            if let Some(name) = fx.masks.get(i) {
                if let Some(padding) = layer_value(&fx.mask_clip_padding, i).flatten() {
                    let clip = self.painting_box(r, padding);
                    c.vg.intersect_scissor(clip.x, clip.y, clip.w, clip.h);
                }
                if let Some(id) = c.image(name) {
                    let r = self.mask_rect(c, r, i, id);
                    let (w, h) = (r.w, r.h);
                    let m = c.vg.transform();
                    let (x, y) = m.transform_point(r.x, r.y);
                    let (right, bottom) = m.transform_point(r.x + r.w, r.y + r.h);
                    let kind = if layer_value(&fx.luminance, i).unwrap_or(false) {
                        MaskKind::Luminance
                    } else {
                        MaskKind::Alpha
                    };
                    effects = if w <= 0. || h <= 0. {
                        effects.with_opacity(0.)
                    } else {
                        effects.with_mask(
                            id,
                            kind,
                            x.min(right),
                            y.min(bottom),
                            (right - x).abs(),
                            (bottom - y).abs(),
                        )
                    };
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
    fn mask_rect(&self, c: &Canvas, r: Rect, i: usize, id: femtovg::ImageId) -> Rect {
        let fx = &self.effects;
        let origin = self.painting_box(r, layer_value(&fx.mask_padding, i).unwrap_or(false));
        let (w, h) = match layer_value(&fx.mask_size, i) {
            Some(size) => size.resolve(origin, c.vg.image_size(id).unwrap_or((1, 1))),
            None => (origin.w, origin.h),
        };
        let [x, y] = layer_value(&fx.mask_pos, i).unwrap_or([Length::Fraction(0.); 2]);
        Rect::new(
            origin.x + x.resolve(origin.w - w),
            origin.y + y.resolve(origin.h - h),
            w,
            h,
        )
    }
    pub fn end(&self, c: &mut Canvas, r: Rect) {
        let fx = &self.effects;
        for _ in &fx.filters {
            c.vg.end_layer();
        }
        // Mask the isolated capture by (1 - bottom alpha) before applying
        // the top mask. Keep destination-out local to this capture.
        if fx.subtract
            && fx.masks.len() == 2
            && let Some(id) = c.image(&fx.masks[1])
        {
            let m = self.mask_rect(c, r, 1, id);
            if m.w > 0. && m.h > 0. {
                c.vg.save();
                if let Some(padding) = layer_value(&fx.mask_clip_padding, 1).flatten() {
                    let clip = self.painting_box(r, padding);
                    c.vg.intersect_scissor(clip.x, clip.y, clip.w, clip.h);
                }
                c.vg.global_composite_operation(femtovg::CompositeOperation::DestinationOut);
                c.rect(m, 0., &Paint::image(id, m.x, m.y, m.w, m.h, 0., 1.));
                c.vg.restore();
            }
        }
        for _ in 0..fx.layers() {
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

#[test]
fn mask_sizes_keep_intrinsic_aspect() {
    for (s, dims) in [
        ("cover", (200., 100.)),
        ("contain", (100., 50.)),
        ("auto", (20., 10.)),
        ("40%", (40., 20.)),
        ("auto 25px", (50., 25.)),
    ] {
        assert_eq!(
            MaskSize::parse(s)
                .unwrap()
                .resolve(Rect::new(0., 0., 100., 100.), (20, 10)),
            dims
        );
    }
    assert!(MaskSize::parse("auto -4%").is_err());
    assert!(Clip::parse("xywh(0 0 -10px 20px)").is_err());
}
#[test]
#[ignore = "requires a GPU"]
fn mask_and_clip_geometry_intersect_on_device() {
    use crate::{
        shader::{upload_rgba, viewport},
        snapshot::read_rgba,
        ui::Ui,
        window::Gpu,
    };
    let (gpu, _) = Gpu::new(&wgpu::Instance::default(), None);
    let mut c = Canvas::new(&gpu);
    let target = viewport(&gpu, &mut c, "result", 80, 40).unwrap();
    let mask = viewport(&gpu, &mut c, "white", 16, 16).unwrap();
    upload_rgba(&gpu, &mask, &[255; 1024]).unwrap();
    let mut ui=Ui::parse("<Window><Box/></Window>","Box{width:80px;height:40px;background:red;mask-image:url(white),url(white);mask-composite:intersect;mask-position:center,left top;mask-size:contain,50% 100%;mask-mode:alpha,luminance;clip-path:xywh(0 10px 100% 50% round 2px)}").unwrap();
    ui.try_layout(80., 40.).unwrap();
    c.frame(&gpu, &target, 1., |c, _| ui.draw(c, |_, _| {}));
    let data = read_rgba(&gpu, &target).unwrap();
    for (x, y, red) in [(10, 20, 0), (30, 20, 255), (30, 5, 0), (50, 20, 0)] {
        assert_eq!(data[(y * 80 + x) * 4], red, "{x} {y}")
    }
}

#[test]
fn adjacent_gaussians_keep_effect_boundaries() {
    let passes = filter_chain("blur(3px) blur(4px) contrast() blur() blur(7px)").unwrap();
    assert!(matches!(
        passes[0].filters.as_slice(),
        [
            ImageFilter::GaussianBlur {
                sigma_x: 5.,
                sigma_y: 5.
            },
            _,
            ImageFilter::GaussianBlur {
                sigma_x: 7.,
                sigma_y: 7.
            }
        ]
    ));
    let mut fx = Effects::default();
    fx.set("backdrop-filter", "blur(3px) blur(4px)").unwrap();
    assert_eq!(fx.backdrop, 5.);
    assert!(fx.set("backdrop-filter", "blur(2px) opacity(0.5)").is_err());
    assert!(filter_chain("blur(4px) blur(-2px)").is_err());
}
