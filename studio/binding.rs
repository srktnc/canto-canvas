//! The design surface shows sample values. Only the exported component
//! substitutes typed Rust properties or emits interactive controls.
use super::*;
use serde::{Deserialize, Serialize};

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub enum Kind {
    String,
    Integer,
    Float,
    Visible,
    Click,
    Toggle,
    Slider,
}
impl Kind {
    pub const ALL: [Self; 7] = [
        Self::String,
        Self::Integer,
        Self::Float,
        Self::Visible,
        Self::Click,
        Self::Toggle,
        Self::Slider,
    ];
    pub fn label(self) -> &'static str {
        match self {
            Self::String => "String",
            Self::Integer => "i32",
            Self::Float => "f32",
            Self::Visible => "Visible",
            Self::Click => "Click",
            Self::Toggle => "Toggle",
            Self::Slider => "Slider",
        }
    }
    pub fn prop(self) -> Option<&'static str> {
        match self {
            Self::Click => None,
            Self::Toggle | Self::Visible => Some("bool"),
            Self::Slider => Some("f32"),
            other => Some(other.label()),
        }
    }
    pub fn supports(self, layer: &Layer) -> bool {
        match self {
            Self::Visible => true,
            Self::Slider => layer.asset.is_none() && layer.text.is_none(),
            _ => layer.text.is_some(),
        }
    }
}
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct Binding {
    pub kind: Kind,
    pub name: String,
}
impl Binding {
    pub fn parse(value: &str) -> Result<Self, String> {
        let (kind, name) = value
            .split_once(' ')
            .ok_or("Expected a binding kind and Rust name")?;
        let kind = Kind::ALL
            .into_iter()
            .find(|k| k.label() == kind)
            .ok_or("Unknown binding kind")?;
        Ok(Self {
            kind,
            name: name.into(),
        })
    }
}
impl Studio {
    pub fn binding_editor(&mut self) {
        let layer = &self.project.layers[self.selected];
        let current = layer.binding.as_ref();
        self.kind = current.map_or(
            if layer.text.is_some() {
                Kind::String
            } else {
                Kind::Visible
            },
            |b| b.kind,
        );
        self.binding_name = Editor::new(current.map_or("", |b| b.name.as_str()), false);
    }
    pub fn set_binding(&mut self, apply: bool) {
        let mut next = self.project.clone();
        next.layers[self.selected].binding = apply.then(|| Binding {
            kind: self.kind,
            name: self.binding_name.document.text().trim().into(),
        });
        match next.view() {
            Err(e) => self.message = e,
            Ok(view) => {
                self.checkpoint();
                self.project = next;
                self.view = view;
                self.binding_editor();
                self.message = if apply {
                    "Binding validated for Postcard.ui and postcard.rs"
                } else {
                    "Binding removed"
                }
                .into();
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn validate_bindings_atomically_and_compile_export() {
        let mut s = Studio::new();
        s.select(5);
        s.kind = Kind::String;
        s.binding_name = Editor::new("type", false);
        s.set_binding(true);
        assert!(s.undo.is_empty());
        assert!(s.project.layers[5].binding.is_none());
        for (index, kind, name) in [
            (5, Kind::String, "title"),
            (4, Kind::Click, "Open"),
            (6, Kind::Toggle, "active"),
            (0, Kind::Visible, "active"),
            (3, Kind::Slider, "level"),
        ] {
            s.select(index);
            s.kind = kind;
            s.binding_name = Editor::new(name, false);
            s.set_binding(true);
            assert!(s.project.layers[index].binding.is_some(), "{}", s.message);
        }
        let (xml, css) = s.project.source();
        let imported = Project::from_sources(&xml, &css).unwrap();
        assert_eq!(imported.source(), (xml, css));
        let dir =
            std::env::temp_dir().join(format!("canto-studio-bindings-{}", std::process::id()));
        imported.export(&dir, &[]).unwrap();
        let rust = fs::read_to_string(dir.join("postcard.rs")).unwrap();
        let generated = canto_canvas::compiler::compile_file(
            &dir.join("Postcard.ui"),
            &dir.join("Postcard.css"),
        )
        .unwrap();
        fs::remove_dir_all(dir).unwrap();
        assert_eq!(generated.rust, rust);
        for needle in [
            "pub title: String",
            "props.title",
            "Event::Open",
            "!props.active",
            "props.level = *amount",
        ] {
            assert!(rust.contains(needle), "missing {needle}");
        }
        s.restore(true);
        assert!(s.project.layers[3].binding.is_none());
    }
}
