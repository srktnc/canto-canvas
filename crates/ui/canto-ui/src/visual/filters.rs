//! Compile a bounded, linear SVG filter chain. No file or URL resolution.
use super::{ImageFilter as F, non_negative, number};
use femtovg::{MorphologyOperator, Transform2D, TurbulenceKind};
use std::collections::HashMap;

#[derive(Default)]
pub(crate) struct Filters(HashMap<String, Vec<F>>);

fn pair(s: &str) -> Result<[f32; 2], String> {
    let mut items = s.split([',', ' ', '\t', '\n']).filter(|s| !s.is_empty());
    let x = non_negative(number(items.next().ok_or("missing SVG filter length")?)?)?;
    let y = items.next().map(number).transpose()?.unwrap_or(x);
    if items.next().is_some() {
        return Err("expected one or two SVG filter lengths".into());
    }
    Ok([x, non_negative(y)?])
}

fn primitive(n: roxmltree::Node<'_, '_>) -> Result<F, String> {
    if n.has_attribute("in2") {
        return Err("SVG filter branching is unsupported".into());
    }
    Ok(match n.tag_name().name() {
        "feGaussianBlur" => {
            let [sigma_x, sigma_y] = pair(n.attribute("stdDeviation").unwrap_or("0"))?;
            F::GaussianBlur { sigma_x, sigma_y }
        }
        "feMorphology" => {
            let [radius_x, radius_y] = pair(n.attribute("radius").unwrap_or("0"))?;
            if radius_x.max(radius_y) > 512. {
                return Err("SVG morphology radius exceeds 512px".into());
            }
            let operator = match n.attribute("operator").unwrap_or("erode") {
                "erode" => MorphologyOperator::Erode,
                "dilate" => MorphologyOperator::Dilate,
                _ => return Err("invalid morphology operator".into()),
            };
            F::Morphology {
                radius_x,
                radius_y,
                operator,
            }
        }
        "feOffset" => F::Offset {
            dx: number(n.attribute("dx").unwrap_or("0"))?,
            dy: number(n.attribute("dy").unwrap_or("0"))?,
        },
        "feComponentTransfer" => {
            let mut matrix = F::IDENTITY_MATRIX;
            let mut used = [false; 4];
            for channel in n.children().filter(|node| node.is_element()) {
                let i = match channel.tag_name().name() {
                    "feFuncR" => 0,
                    "feFuncG" => 1,
                    "feFuncB" => 2,
                    "feFuncA" => 3,
                    _ => return Err("invalid component transfer channel".into()),
                };
                if std::mem::replace(&mut used[i], true) {
                    return Err("duplicate component transfer channel".into());
                }
                match channel.attribute("type").unwrap_or("identity") {
                    "identity" => (),
                    "linear" => {
                        matrix[i * 6] = number(channel.attribute("slope").unwrap_or("1"))?;
                        matrix[i * 5 + 4] = number(channel.attribute("intercept").unwrap_or("0"))?;
                    }
                    _ => return Err("expected linear or identity component transfer".into()),
                }
            }
            F::ColorMatrix { matrix }
        }
        "feColorMatrix" => {
            let values = n.attribute("values").unwrap_or("").trim();
            match n.attribute("type").unwrap_or("matrix") {
                "matrix" => {
                    let matrix = values
                        .split(|c: char| c.is_whitespace() || c == ',')
                        .filter(|s| !s.is_empty())
                        .map(number)
                        .collect::<Result<Vec<_>, _>>()?
                        .try_into()
                        .map_err(|_| "expected 20 SVG matrix values")?;
                    F::ColorMatrix { matrix }
                }
                "hueRotate" => F::hue_rotate(number(values)?.to_radians()),
                "saturate" => F::saturate(non_negative(number(values)?)?),
                "luminanceToAlpha" => F::luminance_to_alpha(),
                _ => return Err("invalid color matrix type".into()),
            }
        }
        "feTurbulence" => F::Turbulence {
            base_frequency: pair(n.attribute("baseFrequency").unwrap_or("0"))?,
            num_octaves: n
                .attribute("numOctaves")
                .unwrap_or("1")
                .parse::<u32>()
                .map_err(|_| "invalid octaves")?
                .min(10),
            seed: number(n.attribute("seed").unwrap_or("0"))? as i32,
            stitch_tiles: n.attribute("stitchTiles") == Some("stitch"),
            kind: match n.attribute("type").unwrap_or("turbulence") {
                "turbulence" => TurbulenceKind::Turbulence,
                "fractalNoise" => TurbulenceKind::FractalNoise,
                _ => return Err("invalid turbulence type".into()),
            },
            transform: Transform2D::identity(),
        },
        other => return Err(format!("unsupported SVG filter primitive {other}")),
    })
}

impl Filters {
    pub fn parse(svg: &str) -> Result<Self, String> {
        let mut filters = Self::default();
        if svg.is_empty() {
            return Ok(filters);
        }
        let doc = roxmltree::Document::parse(svg).map_err(|e| e.to_string())?;
        for node in doc.descendants().filter(|n| n.has_tag_name("filter")) {
            let id = node
                .attribute("id")
                .filter(|s| !s.is_empty())
                .ok_or("missing SVG filter id")?;
            let mut chain = vec![];
            let mut results = HashMap::new();
            for (count, child) in node.children().filter(|n| n.is_element()).enumerate() {
                if count >= 32 {
                    return Err("too many SVG filter primitives".into());
                }
                match child.attribute("in") {
                    None => (),
                    Some("SourceGraphic") => chain.clear(),
                    Some("SourceAlpha") => {
                        chain.clear();
                        let mut matrix = [0.; 20];
                        matrix[18] = 1.;
                        chain.push(F::ColorMatrix { matrix });
                    }
                    Some(id) => {
                        chain = results
                            .get(id)
                            .cloned()
                            .ok_or_else(|| format!("unknown SVG filter input {id}"))?
                    }
                }
                chain.push(primitive(child)?);
                if let Some(name) = child.attribute("result") {
                    if name.trim().is_empty() || matches!(name, "SourceGraphic" | "SourceAlpha") {
                        return Err("invalid SVG result name".into());
                    }
                    results.insert(name, chain.clone());
                }
            }
            if chain.is_empty() || filters.0.insert(id.into(), chain).is_some() {
                return Err(format!("empty or duplicate SVG filter {id}"));
            }
        }
        Ok(filters)
    }
    pub fn lookup(&self, name: &str) -> Result<&[F], String> {
        name.strip_prefix('#')
            .and_then(|id| self.0.get(id))
            .map(Vec::as_slice)
            .ok_or_else(|| format!("unknown local SVG filter {name}"))
    }
}

#[cfg(test)]
mod tests {
    use crate::ui::Ui;
    #[test]
    fn named_filter_inputs_follow_only_reachable_steps() {
        let svg = "<filter id='a'><feOffset dx='10' result='shift'/><feGaussianBlur in='SourceGraphic' stdDeviation='4'/><feOffset in='shift' dx='2'/></filter>";
        let filters = super::Filters::parse(svg).unwrap();
        assert!(matches!(
            filters.lookup("#a").unwrap(),
            [
                super::F::Offset { dx: 10., .. },
                super::F::Offset { dx: 2., .. }
            ]
        ));
    }

    #[test]
    fn local_filter_references_are_strict() {
        let css = "Box{filter:url(#mist) contrast(110%);color-interpolation-filters:sRGB}";
        let svg = "<svg><defs><filter id='mist'><feTurbulence baseFrequency='.2 .4' type='fractalNoise'/><feGaussianBlur stdDeviation='1 0'/><feMorphology operator='dilate' radius='2'/><feOffset dx='-4'/><feColorMatrix type='hueRotate' values='30'/></filter></defs></svg>";
        Ui::parse_with_filters("<Box/>", css, svg)
            .unwrap()
            .try_layout(80., 40.)
            .unwrap();
        assert!(Ui::parse("<Box/>", css).is_err());
        for bad in [
            "<feOffset in='UnknownGraphic'/>",
            "<feGaussianBlur stdDeviation='-4'/>",
            "<feColorMatrix values='1'/>",
            "<feImage href='remote'/>",
        ] {
            let svg = format!("<filter id='mist'>{bad}</filter>");
            assert!(Ui::parse_with_filters("<Box/>", css, &svg).is_err());
        }
    }
}

#[test]
#[ignore = "requires a GPU adapter"]
fn render_svg_matrix_and_mask_intersection() {
    use crate::{
        paint::Canvas,
        shader::{upload_rgba, viewport},
        ui::Ui,
        window::Gpu,
    };
    let (gpu, _) = Gpu::new(&wgpu::Instance::default(), None);
    let mut canvas = Canvas::new(&gpu);
    let target = viewport(&gpu, &mut canvas, "output", 64, 32).unwrap();
    for (name, offset) in [("left", 0), ("right", 16)] {
        let image = viewport(&gpu, &mut canvas, name, 64, 32).unwrap();
        let mut frame = vec![0; 64 * 32 * 4];
        for (i, pixel) in frame.as_chunks_mut::<4>().0.iter_mut().enumerate() {
            if (offset..offset + 48).contains(&(i % 64)) {
                pixel.fill(255)
            }
        }
        upload_rgba(&gpu, &image, &frame).unwrap();
    }
    let mut ui=Ui::parse_with_filters("<Root><Box/></Root>",
        "Root{background:black}Box{width:64px;height:32px;background:red;filter:url(#swap);mask-image:url(left),url(right);mask-composite:intersect}",
        "<filter id='swap'><feColorMatrix values='0 1 0 0 0 1 0 0 0 0 0 0 1 0 0 0 0 0 1 0'/></filter>").unwrap();
    ui.try_layout(64., 32.).unwrap();
    canvas.frame(&gpu, &target, 1., |c, _| ui.draw(c, |_, _| {}));
    let pixels = crate::snapshot::read_rgba(&gpu, &target).unwrap();
    for (x, g) in [(8, 0), (32, 255), (56, 0)] {
        let i = (16 * 64 + x) * 4;
        assert_eq!(&pixels[i..i + 4], &[0, g, 0, 255]);
    }
    let mut ui=Ui::parse("<Root><Box/></Root>","Root{background:black}Box{width:64px;height:32px;background:red;mask-image:url(left),url(right);mask-composite:subtract;clip-path:polygon(evenodd,0 0,100% 0,100% 100%,0 100%)}").unwrap();
    ui.try_layout(64., 32.).unwrap();
    canvas.frame(&gpu, &target, 1., |c, _| ui.draw(c, |_, _| {}));
    let pixels = crate::snapshot::read_rgba(&gpu, &target).unwrap();
    for (x, r) in [(8, 255), (32, 0), (56, 0)] {
        let i = (16 * 64 + x) * 4;
        assert_eq!(&pixels[i..i + 4], &[r, 0, 0, 255]);
    }
}
