//! Theme tokens, form constraints, vector icons and GPU mesh fills.
//! Call `Theme::parse` to add foundation styles before application CSS.
use crate::{
    paint::{Canvas, Color, Paint, Path, Rect},
    shader::{Shader, ShaderParams},
    ui::Ui,
    window::Gpu,
};
use std::fmt::Write;
use unicode_segmentation::UnicodeSegmentation;

/// Presets share the same semantic tokens and component class names.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Theme {
    Dark,
    Light,
    #[default]
    Glass,
    Minimal,
}

/// Color tokens used by both canvas callbacks and generated CSS.
#[derive(Clone, Copy)]
pub struct Palette {
    pub ground: Color,
    pub panel: Color,
    pub raised: Color,
    pub ink: Color,
    pub muted: Color,
    pub edge: Color,
    pub accent: Color,
    pub positive: Color,
    pub negative: Color,
    pub secondary: Color,
}
impl Theme {
    pub const ALL: [Self; 4] = [Self::Glass, Self::Dark, Self::Light, Self::Minimal];
    pub fn name(self) -> &'static str {
        match self {
            Self::Dark => "Dark",
            Self::Light => "Light",
            Self::Glass => "Glass",
            Self::Minimal => "Minimal",
        }
    }
    pub fn is_dark(self) -> bool {
        matches!(self, Self::Dark | Self::Glass)
    }
    pub fn palette(self) -> Palette {
        let [
            ground,
            panel,
            raised,
            ink,
            muted,
            edge,
            accent,
            positive,
            negative,
            secondary,
        ] = match self {
            Self::Dark => [
                "121418", "1b1f25", "292e37", "f6f7fa", "afb6c2", "363b45", "ffbc72", "6ce2af",
                "ff8b8b", "a897ff",
            ],
            Self::Glass => [
                "101922", "121f2cd8", "2a3a4c", "f8fafc", "a6bbce", "a0bfd134", "ffbd73", "69e0be",
                "ff8e91", "b1a6ff",
            ],
            Self::Light => [
                "f1f3f7", "ffffff", "f1f4f9", "17202e", "546275", "dce1ea", "ae5314", "08765e",
                "bf3742", "6652bc",
            ],
            Self::Minimal => [
                "fbfbfa", "fbfbfa", "eaeae7", "141514", "535853", "d0d1ce", "1b5147", "14745a",
                "af3b31", "5468a1",
            ],
        }
        .map(Color::hex);
        Palette {
            ground,
            panel,
            raised,
            ink,
            muted,
            edge,
            accent,
            positive,
            negative,
            secondary,
        }
    }
    /// Create a full stylesheet. Unlayered application rules can override
    /// the palette, measurements and motion tokens in the foundation layer.
    pub fn stylesheet(self, css: &str) -> String {
        let preset = match self {
            Self::Dark => include_str!("design/dark.css"),
            Self::Glass => include_str!("design/glass.css"),
            Self::Light => include_str!("design/light.css"),
            Self::Minimal => include_str!("design/minimal.css"),
        };
        let p = self.palette();
        let mut out = String::from("@layer canto { :root {");
        for (name, c) in [
            ("ground", p.ground),
            ("panel", p.panel),
            ("raised", p.raised),
            ("ink", p.ink),
            ("muted", p.muted),
            ("edge", p.edge),
            ("accent", p.accent),
            ("positive", p.positive),
            ("negative", p.negative),
            ("secondary", p.secondary),
        ] {
            write!(
                &mut out,
                "--cc-{name}:#{:02x}{:02x}{:02x}{:02x};",
                (c.r * 255.).round() as u8,
                (c.g * 255.).round() as u8,
                (c.b * 255.).round() as u8,
                (c.a * 255.).round() as u8
            )
            .unwrap();
        }
        out.push_str("}\n");
        out.push_str(include_str!("design/components.css"));
        out.push_str(preset);
        out.push_str("}\n");
        out.push_str(css);
        out
    }
    pub fn parse(self, xml: &str, css: &str) -> Result<Ui, String> {
        let mut ui = Ui::parse(xml, &self.stylesheet(css))?;
        ui.set_dark(self.is_dark());
        Ok(ui)
    }
}

/// Run rules in order, returning the first failing diagnostic. Empty optional
/// fields bypass constraints unless Required is present.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Rule {
    Required,
    Length { min: usize, max: usize },
    Range { min: f64, max: f64 },
    Email,
}
pub fn validate(value: &str, rules: &[Rule]) -> Result<(), String> {
    let s = value.trim();
    if s.is_empty() {
        return if rules.contains(&Rule::Required) {
            Err("Enter a value.".into())
        } else {
            Ok(())
        };
    }
    for rule in rules {
        match *rule {
            Rule::Required => (),
            Rule::Length { min, max } => {
                if !(min..=max).contains(&s.graphemes(true).count()) {
                    return Err(format!("Use {min} to {max} characters."));
                }
            }
            Rule::Range { min, max } => {
                if !s
                    .parse::<f64>()
                    .is_ok_and(|n| n.is_finite() && (min..=max).contains(&n))
                {
                    return Err(format!("Enter a number from {min} to {max}."));
                }
            }
            Rule::Email => {
                let valid = s.split_once('@').is_some_and(|(user, domain)| {
                    !user.is_empty()
                        && !domain.contains('@')
                        && domain.contains('.')
                        && domain.split('.').all(|p| !p.is_empty())
                });
                if !valid || s.chars().any(char::is_whitespace) {
                    return Err("Enter an email address.".into());
                }
            }
        }
    }
    Ok(())
}

#[derive(Clone, Copy, Debug)]
pub enum Icon {
    Chart,
    ArrowUp,
    ArrowDown,
    Target,
    Check,
    Close,
    Add,
    Calendar,
    Theme,
    Cart,
    Receipt,
    User,
}
impl Icon {
    pub fn draw(self, c: &mut Canvas, r: Rect, ink: Color) {
        let n = r.w.min(r.h);
        if n <= 0. {
            return;
        }
        let (x, y) = r.center();
        c.vg.save();
        c.vg.translate(x - n * 0.5, y - n * 0.5);
        c.vg.scale(n / 24., n / 24.);
        let mut p = Path::new();
        let line = |p: &mut Path, pts: &[(f32, f32)]| {
            p.move_to(pts[0].0, pts[0].1);
            for &(x, y) in &pts[1..] {
                p.line_to(x, y)
            }
        };
        match self {
            Self::Chart => {
                line(&mut p, &[(3., 4.), (3., 21.), (21., 21.)]);
                line(&mut p, &[(6., 15.), (11., 9.), (15., 12.), (21., 4.)])
            }
            Self::ArrowUp | Self::ArrowDown => {
                if matches!(self, Self::ArrowDown) {
                    c.vg.translate(0., 24.);
                    c.vg.scale(1., -1.)
                }
                line(&mut p, &[(5., 19.), (19., 5.)]);
                line(&mut p, &[(7., 5.), (19., 5.), (19., 17.)]);
            }
            Self::Target => {
                p.circle(12., 12., 9.);
                p.circle(12., 12., 5.);
                p.circle(12., 12., 1.);
            }
            Self::Check => line(&mut p, &[(4., 12.), (9., 17.), (20., 6.)]),
            Self::Close => {
                line(&mut p, &[(5., 5.), (19., 19.)]);
                line(&mut p, &[(19., 5.), (5., 19.)]);
            }
            Self::Add => {
                line(&mut p, &[(12., 4.), (12., 20.)]);
                line(&mut p, &[(4., 12.), (20., 12.)]);
            }
            Self::Calendar => {
                p.rounded_rect(3., 5., 18., 16., 3.);
                line(&mut p, &[(3., 10.), (21., 10.)]);
                for x in [8., 16.] {
                    line(&mut p, &[(x, 3.), (x, 7.)]);
                }
            }
            Self::Theme => {
                p.circle(12., 12., 9.);
                line(&mut p, &[(12., 3.), (12., 21.)]);
                for y in [8., 12., 16.] {
                    line(&mut p, &[(12., y), (19., y)]);
                }
            }
            Self::Cart => {
                line(
                    &mut p,
                    &[
                        (2., 4.),
                        (5., 4.),
                        (8., 16.),
                        (18., 16.),
                        (21., 7.),
                        (6., 7.),
                    ],
                );
                p.circle(9., 20., 1.);
                p.circle(17., 20., 1.);
            }
            Self::Receipt => {
                line(
                    &mut p,
                    &[
                        (5., 21.),
                        (5., 3.),
                        (19., 3.),
                        (19., 21.),
                        (15., 18.),
                        (12., 21.),
                        (9., 18.),
                        (5., 21.),
                    ],
                );
                for y in [8., 12.] {
                    line(&mut p, &[(9., y), (15., y)]);
                }
            }
            Self::User => {
                p.circle(12., 8., 4.);
                p.move_to(4., 21.);
                p.bezier_to(4., 13., 20., 13., 20., 21.);
            }
        }
        let mut paint = Paint::color(ink);
        paint.set_line_width(1.8);
        paint.set_line_cap(femtovg::LineCap::Round);
        paint.set_line_join(femtovg::LineJoin::Round);
        c.vg.stroke_path(&p, &paint);
        c.vg.restore();
    }
}

/// GPU bicubic color patch driven by four corners and a center control point.
/// Register once, then bind the supplied name via background-image: url(...).
pub struct MeshGradient {
    shader: Shader,
    texture: wgpu::Texture,
}
impl MeshGradient {
    /// Colors are ordered clockwise from top left, followed by the center.
    pub fn new(
        gpu: &Gpu,
        canvas: &mut Canvas,
        name: &str,
        size: [u32; 2],
        colors: [Color; 5],
    ) -> Result<Self, String> {
        let mut source = String::new();
        for (i, c) in colors.into_iter().enumerate() {
            if ![c.r, c.g, c.b, c.a].into_iter().all(f32::is_finite) {
                return Err("non-finite mesh color".into());
            }
            writeln!(
                &mut source,
                "const c{i}=vec4f({:.8},{:.8},{:.8},{:.8});",
                c.r, c.g, c.b, c.a
            )
            .unwrap();
        }
        source.push_str(include_str!("design/mesh.wgsl"));
        let shader = Shader::new(gpu, &source, wgpu::TextureFormat::Rgba8Unorm)?;
        let texture = shader.image(gpu, canvas, name, size[0], size[1])?;
        Ok(Self { shader, texture })
    }
    pub fn render(&self, gpu: &Gpu, time: f32, center: [f32; 2]) -> Result<(), String> {
        self.shader.render(
            gpu,
            &self.texture,
            ShaderParams {
                time,
                pointer: center,
                ..Default::default()
            },
        )
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn themes_override_defaults_and_validate_inputs() {
        for theme in Theme::ALL {
            let mut ui=theme.parse("<Window><Box class='cc-card'><Button class='cc-button' id='b'>Save</Button></Box></Window>",":root {--cc-radius:12px}").unwrap();
            ui.try_layout(600., 300.).unwrap();
            assert_eq!(ui.computed(1)["border-radius"], "12px");
            assert!(ui.get("b").unwrap().bounds.h > 0.);
        }
        assert!(validate("", &[Rule::Required]).is_err());
        assert!(validate("👋🏾", &[Rule::Length { min: 1, max: 1 }]).is_ok());
        assert!(validate("bad@@example.org", &[Rule::Email]).is_err());
        assert!(validate("NaN", &[Rule::Range { min: 0., max: 20. }]).is_err());
    }
}
