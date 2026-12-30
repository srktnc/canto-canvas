use super::Color;
pub(crate) fn color(s: &str) -> Result<Color, String> {
    let [r, g, b, a] = canto_style::rgba(s)?;
    Ok(Color::rgba(r, g, b, a))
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
