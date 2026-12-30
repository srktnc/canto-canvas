//! Shared vocabulary for editors, command-line clients and model tools.
use super::Program;
pub use canto_compiler::vocabulary::{ATTRIBUTES, TAGS, properties};
use serde_json::{Value, json};
pub fn catalog() -> Value {
    json!({"version":env!("CARGO_PKG_VERSION"),"tags":TAGS,"customTags":true,"attributes":ATTRIBUTES,
 "controls":{"Button":{"required":["id"],"bindings":{"bind-checked":"bool"},"events":{"on-click":"Click"}},"Slider":{"required":["id"],"bindings":{"bind-value":"f32"},"events":{"on-slide":"Slide"}}},
 "themes":crate::design::Theme::ALL.map(|t|t.name().to_ascii_lowercase()),"css":properties().collect::<Vec<_>>()})
}
fn scalar_schema(ty: &str) -> Value {
    match ty {
        "String" => json!({"type":"string"}),
        "bool" => json!({"type":"boolean"}),
        "i32" => json!({"type":"integer","minimum":i32::MIN,"maximum":i32::MAX}),
        "u32" => json!({"type":"integer","minimum":0,"maximum":u32::MAX}),
        "usize" => json!({"type":"integer","minimum":0,"maximum":usize::MAX}),
        "f32" => json!({"type":"number","minimum":-f32::MAX,"maximum":f32::MAX}),

        _ => unreachable!("compiler rejects unknown types"),
    }
}

impl Program {
    /// JSON Schema for this specific component's input object.
    pub fn props_schema(&self) -> Value {
        let mut properties = serde_json::Map::new();
        for (name, ty) in self.props() {
            let value = match ty.as_str() {
                "Vec<String>" => json!({"type":"array","items":{"type":"string"}}),
                "rows" => {
                    let fields = &self.rows[name];
                    let props = fields
                        .iter()
                        .map(|(k, t)| (k.clone(), scalar_schema(t)))
                        .collect::<serde_json::Map<_, _>>();
                    json!({"type":"array","items":{"type":"object","properties":props,"required":fields.keys().collect::<Vec<_>>(),"additionalProperties":false}})
                }
                _ => scalar_schema(ty),
            };
            properties.insert(name.clone(), value);
        }
        json!({"$schema":"https://json-schema.org/draft/2020-12/schema","type":"object","properties":properties,"required":self.props().keys().collect::<Vec<_>>(),"additionalProperties":false})
    }
}
