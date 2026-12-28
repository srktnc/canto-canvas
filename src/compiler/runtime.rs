//! Interpreted component snapshots for previews and live applications.
use super::*;
use crate::ui::Action;
use crate::{application::Component, ui::events::Events};
use serde_json::Value;

#[derive(Default, Debug, PartialEq)]
pub struct Dispatch {
    pub changed: bool,
    pub event: Option<String>,
}

/// Validated component source. Props are checked before replacing a mounted view.
pub struct Program {
    props: BTreeMap<String, String>,
    xml: String,
    css: String,
}
impl Program {
    pub fn parse(source: &str, css: &str) -> Result<Self, String> {
        let mut doc = Template {
            css: css.into(),
            ..Default::default()
        };
        let xml = doc.component(source, &mut Slots::default())?;
        Self::build(doc, xml)
    }
    pub fn load(view: &Path, css: &Path) -> Result<Self, String> {
        let (doc, xml) = expand_file(view, css)?;
        Self::build(doc, xml)
    }
    fn build(doc: Template, xml: String) -> Result<Self, String> {
        let props = doc.props.clone();
        let generated = doc.generate(xml)?;
        Ok(Self {
            props,
            xml: generated.template,
            css: generated.css,
        })
    }
    pub fn props(&self) -> &BTreeMap<String, String> {
        &self.props
    }
    pub fn validate(&self, data: &Value) -> Result<(), String> {
        let obj = data.as_object().ok_or("expected a JSON props object")?;
        for (name, ty) in &self.props {
            let item = obj
                .get(name)
                .ok_or_else(|| format!("missing prop {name}"))?;
            let valid = match ty.as_str() {
                "String" => item.is_string(),
                "bool" => item.is_boolean(),
                "f32" => item.as_f64().is_some_and(|v| (v as f32).is_finite()),
                "i32" => item.as_i64().is_some_and(|v| i32::try_from(v).is_ok()),
                "u32" => item.as_u64().is_some_and(|v| u32::try_from(v).is_ok()),
                "usize" => item.as_u64().is_some_and(|v| usize::try_from(v).is_ok()),
                "Vec<String>" => item
                    .as_array()
                    .is_some_and(|items| items.iter().all(Value::is_string)),
                _ => false,
            };
            if !valid {
                return Err(format!("prop {name} requires {ty}"));
            }
        }
        if let Some(name) = obj.keys().find(|k| !self.props.contains_key(*k)) {
            return Err(format!("unknown prop {name}"));
        }
        Ok(())
    }
    /// Track signals read by the supplied function. Apply queued writes with try_sync.
    pub fn mount(
        self,
        read: impl FnMut() -> Value + 'static,
        events: Events,
    ) -> Result<Component, String> {
        Component::reactive(read, move |data, old| self.render(data, old), events)
    }
    pub fn render(&self, data: &Value, old: Option<&Ui>) -> Result<Ui, String> {
        self.validate(data)?;
        let doc = Document::parse(&self.xml).map_err(|e| e.to_string())?;
        let sheet = Sheet::parse(&self.css)?;
        let mut nodes = vec![];
        for n in doc.descendants().filter(Node::is_element) {
            if n.has_attribute("if") || n.has_attribute("each") {
                return Err("dynamic directives require the generated view".into());
            }
            let depth = n.ancestors().filter(Node::is_element).count() - 1;
            let text = self.interpolate(n.text().unwrap_or_default().trim(), data)?;
            nodes.push(CompiledNode {
                depth,
                tag: n.tag_name().name(),
                id: n.attribute("id").unwrap_or_default().into(),
                src: n.attribute("src").unwrap_or_default(),
                text,
                disabled: n.has_attribute("disabled"),
                rules: sheet.matching(n),
            });
        }
        let mut ui = Ui::from_compiled(&self.css, nodes)?;
        if let Some(old) = old {
            ui.inherit_state(old)
        }
        for n in doc.descendants().filter(Node::is_element) {
            if let Some(el) = n.attribute("id").and_then(|id| ui.get_mut(id)) {
                if let Some(key) = n.attribute("bind-value") {
                    el.value = data[key].as_f64().ok_or("invalid slider prop")? as f32;
                }
                if let Some(key) = n.attribute("bind-checked") {
                    el.checked = data[key].as_bool().ok_or("invalid button prop")?;
                }
            }
        }
        Ok(ui)
    }
    /// Apply a routed action to the model. Ignore stale, disabled and wrong-kind targets.
    pub fn dispatch(&self, ui: &Ui, data: &mut Value, action: &Action) -> Result<Dispatch, String> {
        self.validate(data)?;
        let (id, tag, bind, event) = match action {
            Action::Click(id) => (id, "Button", "bind-checked", "on-click"),
            Action::Slide(id, n) if n.is_finite() => (id, "Slider", "bind-value", "on-slide"),
            _ => return Err("non-finite slider value".into()),
        };
        let doc = Document::parse(&self.xml).map_err(|e| e.to_string())?;
        if ui.get(id).is_none_or(|el| el.tag != tag) {
            return Ok(Dispatch::default());
        }
        for node in doc
            .descendants()
            .filter(|n| n.has_tag_name(tag) && !n.has_attribute("disabled"))
        {
            let Some(base) = node.attribute("id") else {
                continue;
            };
            let depth = node.ancestors().filter(|n| n.has_attribute("key")).count();
            if !(if depth == 0 {
                id == base
            } else {
                row_keys(id, base).is_some_and(|k| k.len() == depth)
            }) {
                continue;
            }
            let mut result = Dispatch {
                changed: false,
                event: node.attribute(event).map(str::to_owned),
            };
            if let Some(key) = node.attribute(bind) {
                let next = match action {
                    Action::Click(_) => Value::Bool(!data[key].as_bool().ok_or("expected bool")?),
                    Action::Slide(_, n) => Value::from(*n),
                };
                result.changed = data[key] != next;
                data[key] = next;
            }
            return Ok(result);
        }
        Ok(Dispatch::default())
    }
    fn interpolate(&self, mut rest: &str, data: &Value) -> Result<String, String> {
        let mut out = String::new();
        while let Some((head, tail)) = rest.split_once('{') {
            out.push_str(head);
            let (key, after) = tail.split_once('}').ok_or("unclosed binding")?;
            let key = key.trim();
            let v = &data[key];
            if let Some(s) = v.as_str() {
                out.push_str(s)
            } else if self.props.get(key).is_some_and(|t| t == "f32") {
                write!(out, "{}", v.as_f64().ok_or("invalid float")? as f32).unwrap();
            } else {
                write!(out, "{v}").unwrap()
            }
            rest = after;
        }
        out.push_str(rest);
        Ok(out)
    }
}
