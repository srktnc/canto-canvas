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

#[derive(Default)]
struct Matches {
    rules: Vec<usize>,
    before: Option<(Vec<usize>, String)>,
    after: Option<(Vec<usize>, String)>,
}

/// Validated component source. Props are checked before replacing a mounted view.
pub struct Program {
    props: BTreeMap<String, String>,
    pub(super) rows: RowTypes,
    matches: Vec<Matches>,
    xml: String,
    dark: Option<bool>,
    css: String,
}
fn valid_scalar(ty: &str, item: &Value) -> bool {
    match ty {
        "String" => item.is_string(),
        "bool" => item.is_boolean(),
        "f32" => item.as_f64().is_some_and(|v| (v as f32).is_finite()),
        "i32" => item.as_i64().is_some_and(|v| i32::try_from(v).is_ok()),
        "u32" => item.as_u64().is_some_and(|v| u32::try_from(v).is_ok()),
        "usize" => item.as_u64().is_some_and(|v| usize::try_from(v).is_ok()),
        _ => false,
    }
}

struct Local<'a> {
    name: &'a str,
    list: &'a str,
    row: &'a Value,
}

impl Program {
    pub fn parse(source: &str, css: &str) -> Result<Self, String> {
        let (doc, xml) = canto_compiler::expand::<Sheet>(source, css)?;
        Self::build(doc, xml)
    }
    /// Parse an explicitly supplied set of UI files without filesystem access.
    pub fn from_sources(
        entry: &Path,
        css: String,
        sources: BTreeMap<PathBuf, String>,
    ) -> Result<Self, String> {
        let (doc, xml) = canto_compiler::expand_sources::<Sheet>(entry, css, sources)?;
        Self::build(doc, xml)
    }
    /// Check loop cardinality in the expanded template before allocating a preview.
    pub fn check_preview_budget(&self, data: &Value, limit: usize) -> Result<(), String> {
        self.validate(data)?;
        let doc = Document::parse(&self.xml).map_err(|e| e.to_string())?;
        let mut total = 0usize;
        for n in doc.descendants().filter(|n| n.is_element()) {
            let mut count = 1usize;
            for expr in n.ancestors().filter_map(|node| node.attribute("each")) {
                let (_, list) = expr.split_once(" in ").ok_or("invalid loop")?;
                count = count.saturating_mul(data[list].as_array().ok_or("invalid list")?.len());
                if count > limit {
                    return Err("expanded list exceeds session limits".into());
                }
            }
            total = total.saturating_add(count);
            if total > limit {
                return Err("expanded view exceeds session limits".into());
            }
        }
        Ok(())
    }
    pub fn load(view: &Path, css: &Path) -> Result<Self, String> {
        let (doc, xml) = canto_compiler::expand_file::<Sheet>(view, css)?;
        Self::build(doc, xml)
    }
    fn build(doc: Template, xml: String) -> Result<Self, String> {
        let dark = doc.dark();
        let props = doc.props().clone();
        let rows = doc.rows().clone();
        let generated = doc.generate::<Sheet>(xml)?;
        // Index the immutable expanded XML, never the variable row stream.
        // Conditions and loops have already passed structural selector checks.
        let parsed = Document::parse(&generated.template).map_err(|e| e.to_string())?;
        let sheet = Sheet::parse(&generated.css)?;
        let mut matches = vec![];
        for n in parsed.descendants().filter(Node::is_element) {
            let index = n.id().get_usize();
            matches.resize_with(index + 1, Matches::default);
            matches[index] = Matches {
                rules: sheet.matching(n),
                before: sheet.generated(n, true)?,
                after: sheet.generated(n, false)?,
            };
        }
        Ok(Self {
            props,
            rows,
            matches,
            xml: generated.template,
            dark,
            css: generated.css,
        })
    }
    /// Call on a change notification. Commit the new template and mounted tree
    /// together only after the existing data and viewport have been validated.
    pub fn reload(
        &mut self,
        view: &Path,
        css: &Path,
        data: &Value,
        ui: &mut Ui,
    ) -> Result<bool, String> {
        let Some(next) = self.replacement(view, css, data, ui)? else {
            return Ok(false);
        };
        *ui = next;
        Ok(true)
    }
    fn replacement(
        &mut self,
        view: &Path,
        css: &Path,
        data: &Value,
        ui: &Ui,
    ) -> Result<Option<Ui>, String> {
        let (doc, xml) = canto_compiler::expand_file::<Sheet>(view, css)?;
        if doc.props() == &self.props
            && doc.rows() == &self.rows
            && self.xml == xml
            && self.css == doc.css()
            && self.dark == doc.dark()
        {
            return Ok(None);
        }
        let next = Self::build(doc, xml)?;
        let mut replacement = next.render(data, Some(ui))?;
        replacement.validate_replacement(ui)?;
        *self = next;
        Ok(Some(replacement))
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
                "Vec<String>" => item
                    .as_array()
                    .is_some_and(|items| items.iter().all(Value::is_string)),
                "rows" => {
                    let rows = item
                        .as_array()
                        .ok_or_else(|| format!("prop {name} requires an array"))?;
                    let fields = &self.rows[name];
                    for (i, row) in rows.iter().enumerate() {
                        let obj = row
                            .as_object()
                            .ok_or_else(|| format!("{name}[{i}] requires an object"))?;
                        for (field, kind) in fields {
                            if !obj.get(field).is_some_and(|v| valid_scalar(kind, v)) {
                                return Err(format!("{name}[{i}].{field} requires {kind}"));
                            }
                        }
                        if let Some(key) = obj.keys().find(|k| !fields.contains_key(*k)) {
                            return Err(format!("unknown field {name}[{i}].{key}"));
                        }
                    }
                    true
                }
                _ => valid_scalar(ty, item),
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
    /// Create a native app with automatic two-way bindings. Named actions
    /// remain available through App::on and App::on_click.
    pub fn app(self, model: crate::reactive::Signal<Value>) -> crate::app::App {
        Self::bound(std::rc::Rc::new(std::cell::RefCell::new(self)), model)
    }
    /// Poll a local component, its nested includes and stylesheet while the preview is open.
    #[cfg(not(target_arch = "wasm32"))]
    pub fn live_app(
        self,
        model: crate::reactive::Signal<Value>,
        view: PathBuf,
        style: PathBuf,
    ) -> crate::app::App {
        let program = std::rc::Rc::new(std::cell::RefCell::new(self));
        let mut app = Self::bound(program.clone(), model.clone());
        app.reload = Some(Box::new(move |ui| {
            model.with(|data| program.borrow_mut().replacement(&view, &style, data, ui))
        }));
        app
    }
    fn bound(
        program: std::rc::Rc<std::cell::RefCell<Self>>,
        model: crate::reactive::Signal<Value>,
    ) -> crate::app::App {
        use crate::ui::events::{EventKind, EventPhase};
        let read = model.clone();
        let view = program.clone();
        crate::app::App::reactive(
            move || read.get(),
            move |data, old| view.borrow().render(data, old),
        )
        .on("", EventPhase::Bubble, move |event, ui| {
            let action = match event.kind {
                EventKind::Click => Action::Click(event.target.clone()),
                EventKind::Slide(v) => Action::Slide(event.target.clone(), v),
                _ => return,
            };
            let mut data = model.get();
            match program.borrow().dispatch(ui, &mut data, &action) {
                Ok(result) if result.changed => model.set(data),
                Err(e) => eprintln!("Canto binding: {e}"),
                _ => {}
            }
        })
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

        let mut snapshot = Snapshot {
            program: self,
            data,

            nodes: vec![],
            inline: vec![],
            attributes: vec![],
            locals: vec![],
            keys: vec![],
            bindings: vec![],
        };
        snapshot.walk(doc.root_element(), 0)?;
        let mut ui = Ui::from_compiled_styled(&self.css, snapshot.nodes, &snapshot.inline)?;
        ui.retain_metadata(&snapshot.attributes)?;
        if let Some(old) = old {
            ui.inherit_state(old)
        }
        if let Some(dark) = self.dark {
            ui.set_dark(dark)
        }
        for (id, value) in snapshot.bindings {
            if let Some(el) = ui.get_mut(&id) {
                match value {
                    Value::Bool(b) => el.checked = *b,
                    _ => el.value = value.as_f64().ok_or("invalid slider prop")? as f32,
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
                let slot = if let Some((local, field)) = key.split_once('.') {
                    let keys = row_keys(id, base).ok_or("invalid row path")?;
                    let mut found = None;
                    for (k, wanted) in loop_keys(node).iter().zip(keys) {
                        let rows = data[k.list].as_array().ok_or("missing list")?;
                        let mut matches = rows.iter().enumerate().filter(|(_, row)| {
                            k.field.map_or(*row, |f| &row[f]).as_str() == Some(wanted)
                        });
                        let Some((pos, _)) = matches.next() else {
                            return Ok(Dispatch::default());
                        };
                        if matches.next().is_some() {
                            return Ok(Dispatch::default());
                        }
                        if k.local == local {
                            found = Some((k.list, pos));
                        }
                    }
                    let (list, pos) = found.ok_or("missing row binding")?;
                    &mut data[list][pos][field]
                } else {
                    &mut data[key]
                };
                let next = match action {
                    Action::Click(_) => Value::Bool(!slot.as_bool().ok_or("expected bool")?),
                    Action::Slide(_, n) => Value::from(*n),
                };
                result.changed = *slot != next;
                *slot = next;
            }
            return Ok(result);
        }
        Ok(Dispatch::default())
    }
    fn interpolate(
        &self,
        mut rest: &str,
        data: &Value,
        locals: &[Local<'_>],
    ) -> Result<String, String> {
        let mut out = String::new();
        while let Some((head, tail)) = rest.split_once('{') {
            out.push_str(head);
            let (key, after) = tail.split_once('}').ok_or("unclosed binding")?;
            let key = key.trim();
            let (name, field) = key
                .split_once('.')
                .map_or((key, None), |(n, f)| (n, Some(f)));
            let (v, float) = if let Some(local) = locals.iter().rev().find(|l| l.name == name) {
                if let Some(field) = field {
                    (&local.row[field], self.rows[local.list][field] == "f32")
                } else {
                    (local.row, false)
                }
            } else {
                (&data[key], self.props.get(key).is_some_and(|t| t == "f32"))
            };
            if let Some(s) = v.as_str() {
                out.push_str(s)
            } else if float {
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

struct Snapshot<'a> {
    program: &'a Program,
    data: &'a Value,

    nodes: Vec<CompiledNode<'a>>,
    inline: Vec<(usize, &'a str)>,
    attributes: Vec<(usize, &'a str, &'a str)>,
    locals: Vec<Local<'a>>,
    keys: Vec<&'a str>,
    bindings: Vec<(String, &'a Value)>,
}
impl<'a> Snapshot<'a> {
    fn walk(&mut self, node: Node<'a, '_>, depth: usize) -> Result<(), String> {
        if node
            .attribute("if")
            .is_some_and(|key| self.data[key] == false)
        {
            return Ok(());
        }
        if let Some(expr) = node.attribute("each") {
            let (local, list) = expr.split_once(" in ").ok_or("invalid loop")?;
            let rows = self.data[list].as_array().ok_or("expected rows")?;
            let key = node.attribute("key");
            let mut seen = std::collections::HashSet::new();
            for row in rows {
                self.locals.push(Local {
                    name: local,
                    list,
                    row,
                });
                if let Some(key) = key {
                    let value = key
                        .split_once('.')
                        .map_or(row, |(_, f)| &row[f])
                        .as_str()
                        .ok_or("expected string row key")?;
                    if value.trim().is_empty() || !seen.insert(value) {
                        return Err(format!("empty or duplicate row key {value:?}"));
                    }
                    self.keys.push(value);
                }
                self.emit(node, depth)?;
                if key.is_some() {
                    self.keys.pop();
                }
                self.locals.pop();
            }
        } else {
            self.emit(node, depth)?
        }
        Ok(())
    }
    fn synthetic(&mut self, depth: usize, tag: &'static str, (rules, text): (Vec<usize>, String)) {
        self.nodes.push(CompiledNode {
            depth,
            tag,
            id: "".into(),
            src: "",
            disabled: false,
            text,
            rules,
        });
    }
    fn emit(&mut self, n: Node<'a, '_>, depth: usize) -> Result<(), String> {
        if let Some((name, field)) = n.attribute("if").and_then(|s| s.split_once('.')) {
            let local = self
                .locals
                .iter()
                .rev()
                .find(|l| l.name == name)
                .ok_or("missing row")?;
            if local.row[field] == false {
                return Ok(());
            }
        }
        if self.nodes.len() >= 100_000 {
            return Err("runtime component exceeds 100,000 nodes".into());
        }
        for attr in n.attributes().filter(|a| metadata(a.name())) {
            self.attributes
                .push((self.nodes.len(), attr.name(), attr.value()));
        }
        if let Some(style) = n.attribute("style") {
            self.inline.push((self.nodes.len(), style))
        }
        let id = n.attribute("id").unwrap_or_default();
        let text = self.program.interpolate(
            n.text().unwrap_or_default().trim(),
            self.data,
            &self.locals,
        )?;
        let matched = &self.program.matches[n.id().get_usize()];
        let before = matched.before.clone();
        let after = matched.after.clone();
        let split = !n.text().unwrap_or_default().trim().is_empty()
            && (before.is_some() || after.is_some());
        let (text, inline) = if split {
            (String::new(), Some(text))
        } else {
            (text, None)
        };
        self.nodes.push(CompiledNode {
            depth,
            tag: n.tag_name().name(),
            id: if self.keys.is_empty() || id.is_empty() {
                id.into()
            } else {
                row_id(id, &self.keys).into()
            },
            src: n.attribute("src").unwrap_or_default(),
            disabled: n.has_attribute("disabled"),
            text,
            rules: matched.rules.clone(),
        });
        if let Some(key) = n
            .attribute("bind-checked")
            .or_else(|| n.attribute("bind-value"))
        {
            let value = if let Some((local, field)) = key.split_once('.') {
                let row = self
                    .locals
                    .iter()
                    .find(|l| l.name == local)
                    .ok_or("missing row binding")?
                    .row;
                &row[field]
            } else {
                &self.data[key]
            };
            self.bindings
                .push((self.nodes.last().unwrap().id.to_string(), value));
        }
        if let Some(v) = before {
            self.synthetic(depth + 1, "::before", v)
        }
        if let Some(text) = inline {
            self.synthetic(depth + 1, "::text", (vec![], text))
        }
        for child in n.children().filter(Node::is_element) {
            self.walk(child, depth + 1)?
        }
        if let Some(v) = after {
            self.synthetic(depth + 1, "::after", v)
        }
        Ok(())
    }
}

#[cfg(all(test, not(target_arch = "wasm32")))]
#[test]
fn live_app_keeps_data_and_active_program_on_a_failed_save() {
    let directory = std::env::temp_dir().join(format!("canto-watch-{}", std::process::id()));
    std::fs::create_dir_all(&directory).unwrap();
    let view = directory.join("view.ui");
    let style = directory.join("view.css");
    std::fs::write(&style, "").unwrap();
    let initial = "<Component props='name:String'><Text id='t'>{name}</Text></Component>";
    std::fs::write(&view, initial).unwrap();
    let model = crate::reactive::signal(serde_json::json!({"name":"A"}));
    let mut app =
        Program::load(&view, &style)
            .unwrap()
            .live_app(model.clone(), view.clone(), style);
    let mut poll = app.reload.take().unwrap();
    let mut component = app.build().unwrap();
    assert!(poll(&component.ui).unwrap().is_none());
    std::fs::write(&view, "<Broken").unwrap();
    assert!(poll(&component.ui).is_err());
    model.set(serde_json::json!({"name":"B"}));
    assert!(component.try_sync().unwrap());
    assert_eq!(component.ui.get("t").unwrap().text, "B");
    std::fs::write(&view, initial.replace("{name}", "Hello {name}")).unwrap();
    let next = poll(&component.ui).unwrap().unwrap();
    component.replace_view(next);
    assert_eq!(component.ui.get("t").unwrap().text, "Hello B");
    model.set(serde_json::json!({"name":"C"}));
    assert!(component.try_sync().unwrap());
    assert_eq!(component.ui.get("t").unwrap().text, "Hello C");
    std::fs::remove_dir_all(directory).unwrap();
}
