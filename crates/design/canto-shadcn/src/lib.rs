//! Use a `dark` class on the root for dark tokens. Append application CSS last.
//! Adapted from shadcn/ui, Copyright (c) 2023 shadcn. See [LICENSE].
pub const LICENSE: &str = include_str!("licenses/shadcn-MIT.txt");
pub const TOKENS: &str = include_str!("theme.css");
pub const COMPONENTS: &str = include_str!("components.css");
pub fn stylesheet(overrides: &str) -> String {
    [TOKENS, COMPONENTS, overrides].concat()
}

mod model;
pub use model::*;

/// Hex values without the leading hash, usable directly by native color constructors.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Tokens {
    pub background: &'static str,
    pub foreground: &'static str,
    pub card: &'static str,
    pub primary: &'static str,
    pub on_primary: &'static str,
    pub secondary: &'static str,
    pub hover: &'static str,
    pub muted: &'static str,
    pub border: &'static str,
    pub ring: &'static str,
    pub danger: &'static str,
    pub success: &'static str,
}
pub const DARK: Tokens = Tokens {
    background: "0a0a0a",
    foreground: "fafafa",
    card: "161616",
    primary: "f5f5f5",
    on_primary: "171717",
    secondary: "2b2b2b",
    hover: "353535",
    muted: "ababab",
    border: "323232",
    ring: "c4c4c4",
    danger: "fda4af",
    success: "76d7a2",
};
pub const LIGHT: Tokens = Tokens {
    background: "fafafa",
    foreground: "0a0a0a",
    card: "ffffff",
    primary: "171717",
    on_primary: "fafafa",
    secondary: "f1f1f1",
    hover: "ebebeb",
    muted: "636363",
    border: "e2e2e2",
    ring: "575757",
    danger: "be123c",
    success: "137343",
};
#[test]
fn native_colors_match_the_bundled_css() {
    let (light, dark) = TOKENS.split_once(":root.dark").unwrap();
    for (css, t) in [(light, LIGHT), (dark, DARK)] {
        for (key, value) in [
            ("foreground", t.foreground),
            ("background", t.background),
            ("card", t.card),
            ("primary", t.primary),
            ("primary-foreground", t.on_primary),
            ("secondary", t.secondary),
            ("accent", t.hover),
            ("border", t.border),
            ("ring", t.ring),
            ("muted-foreground", t.muted),
            ("error", t.danger),
            ("success", t.success),
        ] {
            assert!(css.contains(&format!("--{key}: #{value};")), "{key}");
        }
    }
}

impl Tokens {
    /// Namespaced properties avoid overwriting existing application variables.
    pub fn variables(&self) -> String {
        let mut css = String::from(":root{");
        for (key, value) in [
            ("bg", self.background),
            ("fg", self.foreground),
            ("card", self.card),
            ("primary", self.primary),
            ("on-primary", self.on_primary),
            ("secondary", self.secondary),
            ("hover", self.hover),
            ("muted", self.muted),
            ("border", self.border),
            ("ring", self.ring),
            ("danger", self.danger),
            ("success", self.success),
        ] {
            if value.len() == 6 && value.bytes().all(|b| b.is_ascii_hexdigit()) {
                css.push_str(&format!("--cn-{key}:#{value};"));
            }
        }
        css.push('}');
        css
    }
    /// Apply the native control palette without changing application geometry.
    pub fn application(&self, app: &str) -> String {
        [
            self.variables().as_str(),
            include_str!("application.css"),
            app,
        ]
        .concat()
    }
}
#[test]
fn custom_theme_retains_application_priority() {
    let t = Tokens {
        primary: "0f766e",
        ..LIGHT
    };
    let css = t.application("Button{height:42px}");
    assert!(css.contains("--cn-primary:#0f766e"));
    assert!(css.ends_with("height:42px}"));
}

mod controls;
pub use controls::*;

/// Native painters use the same state colors as the XML controls.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct ButtonStyle {
    pub fill: &'static str,
    pub ink: &'static str,
    pub border: &'static str,
    pub radius: u8,
}
impl Tokens {
    pub const fn button(self, selected: bool, hovered: bool, focused: bool) -> ButtonStyle {
        ButtonStyle {
            fill: if selected {
                self.primary
            } else if hovered {
                self.hover
            } else {
                self.secondary
            },
            ink: if selected {
                self.on_primary
            } else {
                self.foreground
            },
            border: if focused { self.ring } else { self.border },
            radius: 7,
        }
    }
}
