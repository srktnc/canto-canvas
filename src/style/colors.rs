use super::{Color, Part, css, serialize, trim};
use color::{ColorSpaceTag as Space, DynamicColor, HueDirection as Hue};

fn stop(parts: &[Part]) -> Result<(DynamicColor, Option<f32>), String> {
    let (mut value, mut weight) = (None, None);
    for part in trim(parts).iter().filter(|p| p.raw != " ") {
        if let Some(pct) = part.raw.strip_suffix('%') {
            let pct = pct.parse::<f32>().map_err(|_| "invalid color percentage")?;
            if !(0. ..=100.).contains(&pct) || weight.replace(pct / 100.).is_some() {
                return Err("expected one percentage between 0 and 100".into());
            }
        } else {
            let c = if part.raw == "color-mix(" {
                mix(&part.children)?
            } else {
                color::parse_color(&serialize(std::slice::from_ref(part)))
                    .map_err(|_| "invalid color stop")?
            };
            if value.replace(c).is_some() {
                return Err("too many colors in one stop".into());
            }
        }
    }
    Ok((value.ok_or("missing color")?, weight))
}
fn mix(parts: &[Part]) -> Result<DynamicColor, String> {
    let mut args = parts.split(|p| p.raw == ",");
    let interpolation = serialize(args.next().unwrap());
    let mut words = interpolation.split_whitespace();
    if words.next() != Some("in") {
        return Err("expected color interpolation space".into());
    }
    let space = match words.next() {
        Some("srgb") => Space::Srgb,
        Some("srgb-linear") => Space::LinearSrgb,
        Some("lab") => Space::Lab,
        Some("lch") => Space::Lch,
        Some("oklab") => Space::Oklab,
        Some("oklch") => Space::Oklch,
        Some("hsl") => Space::Hsl,
        Some("hwb") => Space::Hwb,
        Some("display-p3") => Space::DisplayP3,
        _ => return Err("invalid interpolation color space".into()),
    };
    let hue = match words.next() {
        None => Hue::Shorter,
        Some(direction)
            if words.next() == Some("hue")
                && words.next().is_none()
                && matches!(space, Space::Hsl | Space::Hwb | Space::Oklch | Space::Lch) =>
        {
            match direction {
                "shorter" => Hue::Shorter,
                "longer" => Hue::Longer,
                "increasing" => Hue::Increasing,
                "decreasing" => Hue::Decreasing,
                _ => return Err("invalid hue route".into()),
            }
        }
        _ => return Err("invalid interpolation mode".into()),
    };
    let (a, p) = stop(args.next().ok_or("missing first color")?)?;
    let (b, q) = stop(args.next().ok_or("missing second color")?)?;
    let p = p.unwrap_or(1. - q.unwrap_or(0.5));
    let q = q.unwrap_or(1. - p);
    if p + q <= 0. || args.next().is_some() {
        return Err("expected two colors with positive total weight".into());
    }
    Ok(a.interpolate(b, space, hue)
        .eval(q / (p + q))
        .multiply_alpha((p + q).min(1.)))
}
pub(crate) fn color(s: &str) -> Result<Color, String> {
    let value = if s.starts_with("color-mix(") {
        let parts = css::tokens(s)?;
        let [mix_fn] = parts.as_slice() else {
            return Err("invalid color-mix".into());
        };
        mix(&mix_fn.children)?
    } else {
        color::parse_color(s).map_err(|_| format!("invalid color {s}"))?
    };
    let c = value.to_alpha_color::<color::Srgb>().to_rgba8();
    Ok(Color::rgba(c.r, c.g, c.b, c.a))
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn weighted_alpha_and_nested_interpolation() {
        assert_eq!(
            color("color-mix(in srgb, red 75%, blue)").unwrap(),
            Color::rgb(191, 0, 64)
        );
        assert_eq!(
            color("color-mix(in srgb, red 25%, red 25%)").unwrap(),
            Color::rgba(255, 0, 0, 128)
        );
        assert!(color("color-mix(in srgb, red 0%, blue 0%)").is_err());
        assert!(
            color("color-mix(in oklch longer hue, color-mix(in srgb, red, orange), #f80)").is_ok()
        );
    }
}
