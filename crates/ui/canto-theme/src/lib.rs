//! Semantic palettes and base styles for Canto interfaces.
use std::fmt::Write;

/// Presets share the same semantic tokens and component class names.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Preset {
    Dark,
    Light,
    #[default]
    Glass,
    Minimal,
}

/// Color tokens used by both canvas callbacks and generated CSS.
#[derive(Clone, Copy)]
pub struct Palette<C> {
    pub ground: C,
    pub panel: C,
    pub raised: C,
    pub ink: C,
    pub muted: C,
    pub edge: C,
    pub accent: C,
    pub positive: C,
    pub negative: C,
    pub secondary: C,
}
impl Preset {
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
    pub fn palette(self) -> Palette<&'static str> {
        self.map_palette(|hex| hex)
    }
    /// Construct a palette in the renderer's color representation from RGB or RGBA hex values.
    pub fn map_palette<C>(self, color: impl FnMut(&'static str) -> C) -> Palette<C> {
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
        .map(color);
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
            let alpha = if c.len() == 6 { "ff" } else { "" };
            write!(&mut out, "--cc-{name}:#{c}{alpha};").unwrap();
        }
        out.push_str("}\n");
        out.push_str(include_str!("design/components.css"));
        out.push_str(preset);
        out.push_str("}\n");
        out.push_str(css);
        out
    }
}
#[test]
fn layered_tokens_preserve_alpha_and_overrides() {
    let css = Preset::Glass.stylesheet(".a {}");
    assert!(css.contains("--cc-ground:#101922ff;"));
    assert!(css.contains("--cc-panel:#121f2cd8;"));
    assert!(css.ends_with("}\n.a {}"));
}
