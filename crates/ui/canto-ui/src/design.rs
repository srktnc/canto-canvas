//! Theme tokens, form constraints, vector icons and GPU mesh fills.
//! Call `Theme::parse` to add foundation styles before application CSS.
use crate::{
    paint::{Canvas, Color},
    shader::{Shader, ShaderParams},
    ui::Ui,
    window::Gpu,
};
use std::fmt::Write;

/// Presets share the same semantic tokens and component class names.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Theme {
    Dark,
    Light,
    #[default]
    Glass,
    Minimal,
}

/// Semantic tokens mapped to the native canvas color type.
pub type Palette = canto_theme::Palette<Color>;
impl Theme {
    pub const ALL: [Self; 4] = [Self::Glass, Self::Dark, Self::Light, Self::Minimal];
    fn preset(self) -> canto_theme::Preset {
        use canto_theme::Preset;
        match self {
            Self::Dark => Preset::Dark,
            Self::Glass => Preset::Glass,
            Self::Light => Preset::Light,
            Self::Minimal => Preset::Minimal,
        }
    }
    pub fn name(self) -> &'static str {
        self.preset().name()
    }
    pub fn is_dark(self) -> bool {
        self.preset().is_dark()
    }
    pub fn palette(self) -> Palette {
        self.preset().map_palette(Color::hex)
    }
    /// Build the foundation layer followed by application overrides.
    pub fn stylesheet(self, css: &str) -> String {
        self.preset().stylesheet(css)
    }
    pub fn parse(self, xml: &str, css: &str) -> Result<Ui, String> {
        let mut ui = Ui::parse(xml, &self.stylesheet(css))?;
        ui.set_dark(self.is_dark());
        Ok(ui)
    }
}

pub use canto_runtime::{Rule, validate};

pub use canto_icons::Icon;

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

/// Construct an immediate panel host with the same colors as the CSS controls.
#[cfg(all(feature = "shadcn", feature = "widgets"))]
pub fn themed_widgets(tokens: canto_shadcn::Tokens) -> crate::widgets::Widgets {
    let mut widgets = crate::widgets::Widgets::default();
    widgets.theme = crate::widgets::Theme {
        ink: Color::hex(tokens.foreground),
        muted: Color::hex(tokens.muted),
        panel: Color::hex(tokens.card),
        surface: Color::hex(tokens.secondary),
        hover: Color::hex(tokens.hover),
        accent: Color::hex(tokens.primary),
        dark: Color::hex(tokens.on_primary),
    };
    widgets
}
