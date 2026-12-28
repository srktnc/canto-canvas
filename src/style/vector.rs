//! Small SVG-like primitives for icons and charts. Geometry is local to the
//! element's layout box and can be styled without allocating an image.
use super::{Style, color};
use crate::{
    motion::scalar,
    paint::{Canvas, Color, Paint, Path, Rect},
};
use femtovg::{FillRule, LineCap, LineJoin};
use kurbo::{BezPath, PathEl};

#[derive(Clone, Copy, Default)]
struct Length {
    n: f32,
    percent: bool,
}
impl Length {
    fn parse(v: &str, positive: bool) -> Result<Self, String> {
        let n = scalar(
            v.strip_suffix('%')
                .or_else(|| v.strip_suffix("px"))
                .unwrap_or(v),
        )?;
        if positive && n < 0. {
            return Err(format!("negative shape length {v}"));
        }
        Ok(Self {
            n,
            percent: v.ends_with('%'),
        })
    }
    fn resolve(self, span: f32) -> f32 {
        if self.percent {
            self.n * span / 100.
        } else {
            self.n
        }
    }
}
#[derive(Clone, Default)]
struct Geometry {
    x: Length,
    y: Length,
    cx: Length,
    cy: Length,
    r: Length,
    rx: Option<Length>,
    ry: Option<Length>,
    path: Option<BezPath>,
}
#[derive(Clone)]
pub(crate) struct Vector {
    shape: Geometry,
    fill: Option<Color>,
    stroke: Option<Color>,
    fill_rule: FillRule,
    fill_alpha: f32,
    stroke_alpha: f32,
    stroke_width: Length,
    cap: LineCap,
    join: LineJoin,
    miter: f32,
    dash: Vec<f32>,
    offset: f32,
    stroke_first: bool,
    fixed_width: bool,
    aliased: bool,
    markers: [Option<String>; 3],
}
impl Default for Vector {
    fn default() -> Self {
        Self {
            shape: Geometry::default(),
            fill: Some(Color::black()),
            stroke: None,
            fill_rule: FillRule::NonZero,
            fill_alpha: 1.,
            stroke_alpha: 1.,
            stroke_width: Length {
                n: 1.,
                percent: false,
            },
            cap: LineCap::Butt,
            join: LineJoin::Miter,
            miter: 4.,
            dash: vec![],
            offset: 0.,
            stroke_first: false,
            fixed_width: false,
            aliased: false,
            markers: Default::default(),
        }
    }
}
impl Style {
    pub(super) fn set_vector(&mut self, key: &str, v: &str) -> Result<bool, String> {
        let is_vector = matches!(
            key,
            "x" | "y"
                | "cx"
                | "cy"
                | "rx"
                | "ry"
                | "r"
                | "d"
                | "marker"
                | "marker-start"
                | "marker-mid"
                | "marker-end"
                | "paint-order"
                | "vector-effect"
                | "shape-rendering"
                | "fill"
                | "stroke"
        ) || key.starts_with("stroke-")
            || key.starts_with("fill-");
        if !is_vector {
            return Ok(false);
        }
        let a = self.vector.get_or_insert_with(Default::default);
        let ink = || match v {
            "none" => Ok(None),
            _ => color(v).map(Some),
        };
        let invalid = || format!("invalid {key}: {v}");
        match key {
            "fill" => a.fill = ink()?,
            "stroke" => a.stroke = ink()?,
            "fill-opacity" => a.fill_alpha = alpha(v)?,
            "stroke-opacity" => a.stroke_alpha = alpha(v)?,
            "stroke-width" => a.stroke_width = Length::parse(v, true)?,
            "stroke-linecap" => {
                a.cap = match v {
                    "round" => LineCap::Round,
                    "butt" => LineCap::Butt,
                    "square" => LineCap::Square,
                    _ => return Err(invalid()),
                }
            }
            "stroke-linejoin" => {
                a.join = match v {
                    "round" => LineJoin::Round,
                    "bevel" => LineJoin::Bevel,
                    "miter" => LineJoin::Miter,
                    _ => return Err(invalid()),
                }
            }
            "stroke-miterlimit" => {
                a.miter = scalar(v)?;
                if a.miter < 1. {
                    return Err(invalid());
                }
            }
            "stroke-dasharray" => {
                a.dash.clear();
                if v != "none" {
                    for part in v.split([',', ' ', '\t', '\n']).filter(|p| !p.is_empty()) {
                        let n = scalar(part.strip_suffix("px").unwrap_or(part))?;
                        if n < 0. {
                            return Err(invalid());
                        }
                        a.dash.push(n);
                    }
                    if a.dash.iter().all(|&n| n == 0.) {
                        a.dash.clear()
                    }
                    if a.dash.len() % 2 == 1 {
                        a.dash.extend_from_within(..)
                    }
                }
            }
            "stroke-dashoffset" => a.offset = scalar(v.strip_suffix("px").unwrap_or(v))?,
            "fill-rule" => {
                a.fill_rule = match v {
                    "nonzero" => FillRule::NonZero,
                    "evenodd" => FillRule::EvenOdd,
                    _ => return Err(invalid()),
                }
            }
            "marker" | "marker-start" | "marker-mid" | "marker-end" => {
                let value = if v == "none" {
                    None
                } else {
                    Some(crate::visual::url(v)?)
                };
                match key {
                    "marker-start" => a.markers[0] = value,
                    "marker-mid" => a.markers[1] = value,
                    "marker-end" => a.markers[2] = value,
                    _ => a.markers.fill(value),
                }
            }
            "paint-order" => {
                a.stroke_first = match v {
                    "normal" | "fill" | "fill stroke" => false,
                    "stroke" | "stroke fill" => true,
                    _ => return Err(invalid()),
                }
            }
            "vector-effect" => {
                a.fixed_width = match v {
                    "none" => false,
                    "non-scaling-stroke" => true,
                    _ => return Err(invalid()),
                }
            }
            "shape-rendering" => {
                a.aliased = match v {
                    "auto" | "geometricPrecision" => false,
                    "crispEdges" => true,
                    _ => return Err(invalid()),
                }
            }
            "x" => a.shape.x = Length::parse(v, false)?,
            "y" => a.shape.y = Length::parse(v, false)?,
            "cx" => a.shape.cx = Length::parse(v, false)?,
            "cy" => a.shape.cy = Length::parse(v, false)?,
            "r" => a.shape.r = Length::parse(v, true)?,
            "rx" => {
                a.shape.rx = if v == "auto" {
                    None
                } else {
                    Some(Length::parse(v, true)?)
                }
            }
            "ry" => {
                a.shape.ry = if v == "auto" {
                    None
                } else {
                    Some(Length::parse(v, true)?)
                }
            }
            "d" => {
                a.shape.path = if v == "none" {
                    None
                } else {
                    let svg = v
                        .strip_prefix("path(")
                        .and_then(|s| s.strip_suffix(')'))
                        .ok_or_else(invalid)?
                        .trim();
                    let mut parser = cssparser::Parser::new(svg);
                    let data = parser.expect_string().map_err(|_| invalid())?;
                    Some(BezPath::from_svg(data).map_err(|_| invalid())?)
                }
            }
            _ => return Ok(false),
        }
        Ok(true)
    }
}
fn alpha(v: &str) -> Result<f32, String> {
    let n = if let Some(p) = v.strip_suffix('%') {
        scalar(p)? / 100.
    } else {
        scalar(v)?
    };
    Ok(n.clamp(0., 1.))
}
impl Vector {
    pub(super) fn inherit(&self) -> Box<Self> {
        Box::new(Self {
            shape: Geometry::default(),
            fixed_width: false,
            ..self.clone()
        })
    }
    // Restrict analytic geometry to shapes inside their layout box so damage
    // tracking and the vector backend agree on the maximum painted bounds.
    pub(crate) fn analytic(&self, r: Rect, tag: &str) -> Option<crate::paint::SolidBox> {
        if self.aliased || self.stroke.is_some() || self.markers.iter().any(Option::is_some) {
            return None;
        }
        let mut fill = self.fill?;
        fill.a *= self.fill_alpha;
        let g = &self.shape;
        let rx = g.rx.or(g.ry).unwrap_or_default().resolve(r.w);
        let ry = g.ry.or(g.rx).unwrap_or_default().resolve(r.h);
        let (rect, radius) = match tag {
            "Circle" | "Ellipse" => {
                let radius = if tag == "Circle" {
                    g.r.resolve(r.w.hypot(r.h) * std::f32::consts::FRAC_1_SQRT_2)
                } else if rx == ry {
                    rx
                } else {
                    return None;
                };
                let x = g.cx.resolve(r.w);
                let y = g.cy.resolve(r.h);
                if radius <= 0. || x < radius || y < radius || x + radius > r.w || y + radius > r.h
                {
                    return None;
                }
                (
                    Rect::new(r.x + x - radius, r.y + y - radius, 2. * radius, 2. * radius),
                    radius,
                )
            }
            "Rect" if rx == ry && g.x.n == 0. && g.y.n == 0. => (r, rx),
            _ => return None,
        };
        Some(crate::paint::SolidBox {
            rect,
            radius,
            fill,
            stroke: Color::rgba(0, 0, 0, 0),
            width: 0.,
        })
    }
    fn path(&self, r: Rect, tag: &str) -> Option<Path> {
        let mut path = Path::new();
        let g = &self.shape;
        let (x, y) = (r.x + g.x.resolve(r.w), r.y + g.y.resolve(r.h));
        let (cx, cy) = (r.x + g.cx.resolve(r.w), r.y + g.cy.resolve(r.h));
        let rx = g.rx.or(g.ry).unwrap_or_default().resolve(r.w);
        let ry = g.ry.or(g.rx).unwrap_or_default().resolve(r.h);
        match tag {
            "Circle" => path.circle(
                cx,
                cy,
                g.r.resolve(r.w.hypot(r.h) * std::f32::consts::FRAC_1_SQRT_2),
            ),
            "Ellipse" => path.ellipse(cx, cy, rx, ry),
            "Rect" => {
                let (rx, ry) = (rx.min(r.w * 0.5), ry.min(r.h * 0.5));
                if rx == ry {
                    path.rounded_rect(x, y, r.w, r.h, rx)
                } else {
                    let (u, v) = (x + r.w, y + r.h);
                    let a = 0.5522848;
                    path.move_to(x + rx, y);
                    path.line_to(u - rx, y);
                    path.bezier_to(u - rx + a * rx, y, u, y + ry - a * ry, u, y + ry);
                    path.line_to(u, v - ry);
                    path.bezier_to(u, v - ry + a * ry, u - rx + a * rx, v, u - rx, v);
                    path.line_to(x + rx, v);
                    path.bezier_to(x + rx - a * rx, v, x, v - ry + a * ry, x, v - ry);
                    path.line_to(x, y + ry);
                    path.bezier_to(x, y + ry - a * ry, x + rx - a * rx, y, x + rx, y);
                    path.close()
                }
            }
            "Path" => return Some(svg_path(g.path.as_ref()?, r)),
            _ => return None,
        }
        Some(path)
    }
    pub fn paint(&self, c: &mut Canvas, r: Rect, tag: &str, scale: f32) {
        let Some(path) = self.path(r, tag) else {
            return;
        };
        let fill = |c: &mut Canvas| {
            if let Some(mut ink) = self.fill {
                ink.a *= self.fill_alpha;
                let mut p = Paint::color(ink);
                p.set_fill_rule(self.fill_rule);
                p.set_anti_alias(!self.aliased);
                c.vg.fill_path(&path, &p)
            }
        };
        if !self.stroke_first {
            fill(c)
        }
        let w = self
            .stroke_width
            .resolve(r.w.hypot(r.h) * std::f32::consts::FRAC_1_SQRT_2);
        if let Some(mut ink) = self.stroke
            && w > 0.
        {
            ink.a *= self.stroke_alpha;
            let mut p = Paint::color(ink);
            p.set_line_width(if self.fixed_width {
                w / scale.max(0.0001)
            } else {
                w
            });
            p.set_line_join(self.join);
            p.set_line_cap(self.cap);
            p.set_miter_limit(self.miter);
            p.set_line_dash(&self.dash);
            p.set_line_dash_offset(self.offset);
            p.set_anti_alias(!self.aliased);
            c.vg.stroke_path(&path, &p);
        }
        if self.stroke_first {
            fill(c)
        }
        if tag == "Path"
            && self.markers.iter().any(Option::is_some)
            && let Some(curve) = &self.shape.path
        {
            let mut start = kurbo::Point::ORIGIN;
            let commands = curve.elements();
            for (i, cmd) in commands.iter().enumerate() {
                let pt = match *cmd {
                    PathEl::MoveTo(p) => {
                        start = p;
                        p
                    }
                    PathEl::LineTo(p) | PathEl::CurveTo(_, _, p) | PathEl::QuadTo(_, p) => p,
                    PathEl::ClosePath => start,
                };
                let slot = if i == 0 {
                    0
                } else if i + 1 == commands.len() {
                    2
                } else {
                    1
                };
                if let Some(id) = self.markers[slot].as_ref().and_then(|name| c.image(name))
                    && let Ok((w, h)) = c.vg.image_size(id)
                {
                    let (w, h) = (w as f32, h as f32);
                    let (x, y) = (r.x + pt.x as f32 - w * 0.5, r.y + pt.y as f32 - h * 0.5);
                    c.rect(
                        Rect::new(x, y, w, h),
                        0.,
                        &Paint::image(id, x, y, w, h, 0., 1.),
                    );
                }
            }
        }
    }
}

pub(crate) fn svg_path(curve: &BezPath, r: Rect) -> Path {
    let mut path = Path::new();

    for e in curve.elements() {
        let pt = |p: &kurbo::Point| (p.x as f32 + r.x, p.y as f32 + r.y);
        match e {
            PathEl::MoveTo(p) => {
                let (x, y) = pt(p);
                path.move_to(x, y)
            }
            PathEl::LineTo(p) => {
                let (x, y) = pt(p);
                path.line_to(x, y)
            }
            PathEl::QuadTo(a, p) => {
                let (ax, ay) = pt(a);
                let (x, y) = pt(p);
                path.quad_to(ax, ay, x, y)
            }
            PathEl::CurveTo(a, b, p) => {
                let (ax, ay) = pt(a);
                let (bx, by) = pt(b);
                let (x, y) = pt(p);
                path.bezier_to(ax, ay, bx, by, x, y)
            }
            PathEl::ClosePath => path.close(),
        }
    }

    path
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn shape_inheritance_and_invalid_geometry() {
        let mut style = Style::default();
        for (k, v) in [
            ("cx", "50%"),
            ("r", "20px"),
            ("stroke", "red"),
            ("stroke-dasharray", "2px, 4, 3"),
        ] {
            assert!(style.set_vector(k, v).unwrap());
        }
        let child = style.vector.unwrap().inherit();
        assert_eq!(child.stroke, Some(Color::rgb(255, 0, 0)));
        assert_eq!(child.dash.len(), 6);
        assert_eq!(child.shape.r.n, 0.);
        assert!(Style::default().set_vector("r", "-1px").is_err());
    }
}

#[test]
#[ignore = "requires a GPU"]
fn render_vector_paths_clips_and_corners() {
    use crate::{ui::Ui, window::Gpu};
    let (gpu, _) = Gpu::new(&wgpu::Instance::default(), None);
    let target = gpu.device.create_texture(&wgpu::TextureDescriptor {
        label: Some("Shape checks"),
        size: wgpu::Extent3d {
            width: 160,
            height: 40,
            depth_or_array_layers: 1,
        },
        mip_level_count: 1,
        sample_count: 1,
        dimension: wgpu::TextureDimension::D2,
        format: wgpu::TextureFormat::Rgba8Unorm,
        usage: wgpu::TextureUsages::RENDER_ATTACHMENT | wgpu::TextureUsages::COPY_SRC,
        view_formats: &[],
        texture_binding_view_dimension: None,
    });
    let mut ui=Ui::parse("<Window><Circle/><Path/><Box/><Rect/></Window>",r#"
        Window{flex-direction:row}
        Window > *{width:40px;height:40px}
        Circle{cx:50%;cy:50%;r:14px;fill:currentColor;color:#ff0000}
        Path{d:path("M4 4 L36 4 L36 36 L4 36 Z");fill:blue;clip-path:path("M0 0 L20 0 L20 40 L0 40 Z")}
        Box{background:#00ff00;corner:12px notch}
        Rect{x:4px;y:4px;rx:4px;ry:8px;fill:yellow}
    "#).unwrap();
    let mut c = Canvas::new(&gpu);
    ui.try_layout(160., 40.).unwrap();
    c.frame(&gpu, &target, 1., |c, _| ui.draw(c, |_, _| {}));
    let bytes = crate::snapshot::read_rgba(&gpu, &target).unwrap();
    for (x, y, expected) in [
        (20, 20, [255, 0, 0]),
        (1, 1, [0, 0, 0]),
        (50, 20, [0, 0, 255]),
        (70, 20, [0, 0, 0]),
        (88, 8, [0, 0, 0]),
        (100, 20, [0, 255, 0]),
        (140, 20, [255, 255, 0]),
    ] {
        let i = (x + y * 160) * 4;
        assert_eq!(&bytes[i..i + 3], expected, "at {x},{y}");
    }
}

#[test]
#[ignore = "requires a GPU"]
fn nine_slice_frame_and_path_marker_pixels() {
    use crate::{ui::Ui, window::Gpu};
    let (gpu, _) = Gpu::new(&wgpu::Instance::default(), None);
    let target = gpu.device.create_texture(&wgpu::TextureDescriptor {
        label: Some("frame and marker"),
        size: wgpu::Extent3d {
            width: 120,
            height: 40,
            depth_or_array_layers: 1,
        },
        mip_level_count: 1,
        sample_count: 1,
        dimension: wgpu::TextureDimension::D2,
        format: wgpu::TextureFormat::Rgba8Unorm,
        usage: wgpu::TextureUsages::RENDER_ATTACHMENT | wgpu::TextureUsages::COPY_SRC,
        view_formats: &[],
        texture_binding_view_dimension: None,
    });
    let mut c = Canvas::new(&gpu);
    c.load_image("frame",br##"<svg xmlns="http://www.w3.org/2000/svg" width="24" height="24"><rect width="24" height="24" fill="red"/><rect x="8" y="8" width="8" height="8" fill="#00ff00"/></svg>"##).unwrap();
    c.load_image("dot",br##"<svg xmlns="http://www.w3.org/2000/svg" width="8" height="8"><rect width="8" height="8" fill="cyan"/></svg>"##).unwrap();
    let mut ui = Ui::parse(
        "<Window><Box/><Path/></Window>",
        r#"
      Window{flex-direction:row}
      Window>*{width:60px;height:40px}
      Box{border-image:url('frame') 8 fill / 8px round}
      Path{d:path("M8 12 L30 22 L50 10"); fill:none; marker:url('dot');marker-end:none}
    "#,
    )
    .unwrap();
    ui.try_layout(120., 40.).unwrap();
    c.frame(&gpu, &target, 1., |c, _| ui.draw(c, |_, _| {}));
    let bytes = crate::snapshot::read_rgba(&gpu, &target).unwrap();
    for (x, y, expected) in [
        (4, 4, [255, 0, 0]),
        (22, 4, [255, 0, 0]),
        (53, 22, [255, 0, 0]),
        (30, 20, [0, 255, 0]),
        (68, 12, [0, 255, 255]),
        (90, 22, [0, 255, 255]),
        (110, 10, [0, 0, 0]),
    ] {
        let i = (x + y * 120) * 4;
        assert_eq!(&bytes[i..i + 3], expected, "at {x},{y}");
    }
}
