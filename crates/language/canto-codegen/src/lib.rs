//! Emit standalone Rust code from a parsed Canto template.
use canto_parser::{Backend, RowTypes, Template, attr, identifier, loop_keys, metadata};
use roxmltree::{Document, Node};
use std::{collections::BTreeMap, fmt::Write as _, path::PathBuf};
/// Rust source, expanded template and the files Cargo should watch.
pub struct Generated {
    pub rust: String,
    pub template: String,
    pub css: String,
    pub dependencies: Vec<PathBuf>,
}

fn row_type(name: &str) -> String {
    format!("{}{}Row", name[..1].to_ascii_uppercase(), &name[1..])
}

/// Trusted Rust fragments supplied by a typed language frontend.
#[derive(Default)]
pub struct Bindings {
    pub derived: String,
    pub declarations: String,
    pub field_types: BTreeMap<String, String>,
    pub predicates: BTreeMap<String, String>,
    pub handlers: BTreeMap<String, String>,
    pub defaults: BTreeMap<String, String>,
    pub expressions: BTreeMap<String, String>,
}
struct Code<'a, B: Backend> {
    bindings: &'a Bindings,
    sheet: B,
    props: &'a BTreeMap<String, String>,
    rows: &'a RowTypes,
    locals: Vec<(String, String)>,
    keyed: Vec<String>,
    events: BTreeMap<String, bool>,
    arms: String,
    updates: String,
    initial: String,
    body: String,
}
impl<B: Backend> Code<'_, B> {
    fn prop(&self, name: &str, ty: &str) -> Result<(), String> {
        if self.props.get(name).is_some_and(|s| s == ty) {
            Ok(())
        } else {
            Err(format!("{name} must be declared as {ty}"))
        }
    }
    fn field(&self, binding: &str) -> Result<&str, String> {
        let (local, field) = binding
            .split_once('.')
            .ok_or_else(|| format!("expected row.field in {binding}"))?;
        self.locals
            .iter()
            .find(|(name, _)| name == local)
            .and_then(|(_, list)| self.rows.get(list))
            .and_then(|fields| fields.get(field))
            .map(String::as_str)
            .ok_or_else(|| format!("unknown row field {binding}"))
    }
    fn text(&self, s: &str) -> Result<String, String> {
        if !s.contains(['{', '}']) {
            return Ok(format!("{s:?}.into()"));
        }
        let mut fmt = String::new();
        let mut args = String::new();
        let mut rest = s;
        while let Some((before, tail)) = rest.split_once('{') {
            let (binding, after) = tail.split_once('}').ok_or("unclosed text binding")?;
            let binding = binding.trim();
            if before.contains('}') {
                return Err("unmatched }".into());
            }
            fmt.push_str(before);
            fmt.push_str("{}");
            if let Some(expr) = self.bindings.expressions.get(binding) {
                write!(args, ",({expr})").unwrap();
            } else if binding.contains('.') {
                self.field(binding)?;
                write!(args, ",local_{binding}").unwrap();
            } else if let Some((_, list)) = self.locals.iter().find(|(s, _)| s == binding) {
                if self.rows.contains_key(list) {
                    return Err(format!("use {binding}.field for a record"));
                }
                write!(args, ",local_{binding}").unwrap();
            } else {
                match self.props.get(binding).map(String::as_str) {
                    None => return Err(format!("unknown text binding {binding}")),
                    Some("Vec<String>" | "rows") => return Err(format!("use each for {binding}")),
                    Some(_) => write!(args, ",props.{binding}").unwrap(),
                }
            }
            rest = after;
        }
        if rest.contains('}') {
            return Err("unmatched }".into());
        }
        fmt.push_str(rest);
        if fmt == "{}" {
            return Ok(format!("{}.to_string()", &args[1..]));
        }
        Ok(format!("format!({fmt:?}{args})"))
    }
    fn bind_row(
        &mut self,
        n: Node<'_, '_>,
        name: &str,
        value: &str,
        runtime_id: &str,
    ) -> Result<(), String> {
        let (local, field) = value
            .split_once('.')
            .ok_or_else(|| format!("use a keyed row field instead of shared prop {value}"))?;
        let (ty, control, event, assignment) = match (n.tag_name().name(), name) {
            ("Button", "bind-checked") => ("bool", "checked", "Click(id)", format!("!row.{field}")),
            ("Slider", "bind-value") => ("f32", "value", "Slide(id, amount)", "*amount".into()),
            _ => return Err(format!("unsupported row binding {name}")),
        };
        if self.field(value)? != ty {
            return Err(format!("{value} must be {ty}"));
        }
        let path = loop_keys(n);
        let target = path
            .iter()
            .position(|k| k.local == local)
            .ok_or("missing keyed loop")?;
        let id = attr(n, "id")?;
        for k in &path {
            writeln!(
                self.initial,
                "for local_{} in &props.{} {{",
                k.local, k.list
            )
            .unwrap();
        }
        writeln!(
            self.initial,
            "if let Some(control)=ui.get_mut(&{runtime_id}) {{control.{control}=local_{value};}}"
        )
        .unwrap();
        self.initial.push_str(&"}\n".repeat(path.len()));
        if n.has_attribute("disabled") {
            return Ok(());
        }
        let guard = if ty == "f32" {
            "amount.is_finite() && "
        } else {
            ""
        };
        writeln!(self.updates,"::canto_canvas::ui::Action::{event} if {guard}::canto_canvas::compiler::row_keys(id,{id:?}).is_some_and(|k| k.len()=={}) => {{",path.len()).unwrap();
        writeln!(
            self.updates,
            "let keys=::canto_canvas::compiler::row_keys(id,{id:?}).unwrap();"
        )
        .unwrap();
        for (i, k) in path.iter().enumerate() {
            let access = k
                .field
                .map_or_else(|| "item".into(), |f| format!("item.{f}"));
            writeln!(self.updates,"let mut matches=props.{}.iter().enumerate().filter(|(_,item)|{access}.as_str()==keys[{i}]);",k.list).unwrap();
            let pattern = if i == target { "index" } else { "_" };
            writeln!(self.updates,"let Some(({pattern},_))=matches.next() else {{return false}}; if matches.next().is_some() {{return false}}").unwrap();
        }
        writeln!(
            self.updates,
            "let row=&mut props.{}[index];row.{field} = {assignment};}},",
            path[target].list
        )
        .unwrap();
        Ok(())
    }
    fn synthetic_node(&mut self, depth: usize, tag: &str, rules: &[usize], text: &str) {
        writeln!(self.body,"nodes.push(::canto_canvas::compiler::CompiledNode {{ depth: {depth}, tag: {tag:?}, id: \"\".into(), src: \"\", disabled: false, text: {text}, rules: vec!{rules:?} }});").unwrap();
    }
    fn emit(&mut self, n: Node<'_, '_>, depth: usize) -> Result<(), String> {
        let tag = n.tag_name().name();
        let id = n.attribute("id").unwrap_or_default();
        let conditional = n.attribute("if");
        let each = n.attribute("each");
        if depth == 0 && (conditional.is_some() || each.is_some()) {
            return Err("component roots cannot be conditional or repeated".into());
        }
        if let Some(name) = conditional.filter(|name| !name.contains('.')) {
            if let Some(expr) = self.bindings.predicates.get(name) {
                writeln!(self.body, "if {expr} {{").unwrap();
            } else {
                self.prop(name, "bool")?;
                writeln!(self.body, "if props.{name} {{").unwrap();
            }
        }
        let key = n.attribute("key");
        if key.is_some() && each.is_none() {
            return Err("key requires each".into());
        }
        if let Some(expr) = each {
            let (item, list) = expr
                .split_once(" in ")
                .ok_or("use each=\"item in items\"")?;
            identifier(item)?;
            let row = self.rows.contains_key(list);
            if !row {
                self.prop(list, "Vec<String>")?;
            }
            if self.locals.iter().any(|(name, _)| name == item) {
                return Err(format!("repeated loop variable {item}"));
            }
            self.locals.push((item.to_owned(), list.to_owned()));
            if let Some(key) = key
                && row
            {
                let field = key
                    .strip_prefix(item)
                    .and_then(|k| k.strip_prefix('.'))
                    .ok_or_else(|| format!("expected key on {item}.field"))?;
                if self.field(key)? != "String" {
                    return Err(format!("key {key} must be a String"));
                }
                writeln!(self.body,"::canto_canvas::compiler::validate_row_keys(props.{list}.iter().map(|row|row.{field}.as_str()))?;").unwrap();
                self.keyed.push(format!("local_{key}.as_str()"));
            } else if let Some(key) = key {
                if key != item {
                    return Err(format!("expected key={item:?} for {list}"));
                }
                writeln!(
                    self.body,
                    "::canto_canvas::compiler::validate_keys(&props.{list})?;"
                )
                .unwrap();
                self.keyed.push(format!("local_{item}.as_str()"));
            }
            writeln!(self.body, "for local_{item} in &props.{list} {{").unwrap();
        }
        if let Some(name) = conditional.filter(|name| name.contains('.')) {
            if self.field(name)? != "bool" {
                return Err(format!("{name} must be a bool"));
            }
            writeln!(self.body, "if local_{name} {{").unwrap();
        }
        if self.locals.len() != self.keyed.len() && !id.is_empty() {
            return Err(format!(
                "repeated id {id} needs a key on each enclosing loop"
            ));
        }
        let scoped = !self.keyed.is_empty() && !id.is_empty();
        let runtime_id = if scoped {
            format!(
                "::canto_canvas::compiler::row_id({id:?}, &[{}])",
                self.keyed.join(",")
            )
        } else {
            format!("{id:?}")
        };
        for a in n.attributes() {
            let name = a.name();
            let value = a.value();
            if value.contains(['{', '}']) {
                return Err(format!("only text accepts bindings; invalid {name}"));
            }
            if name.starts_with("bind-") {
                if scoped {
                    self.bind_row(n, name, value, &runtime_id)?;
                    continue;
                }
                let (field, event, assignment) = match (tag, name) {
                    ("Slider", "bind-value") => {
                        self.prop(value, "f32")?;
                        ("value", "Slide(id, amount)", "*amount".to_owned())
                    }
                    ("Button", "bind-checked") => {
                        self.prop(value, "bool")?;
                        ("checked", "Click(id)", format!("!props.{value}"))
                    }
                    _ => return Err(format!("unsupported {name} on {tag}")),
                };
                writeln!(self.initial, "if let Some(control) = ui.get_mut({id:?}) {{ control.{field} = props.{value}; }}").unwrap();
                writeln!(self.updates, "::canto_canvas::ui::Action::{event} if id == {id:?} => props.{value} = {assignment},").unwrap();
                continue;
            }
            if !name.starts_with("on-") {
                continue;
            }
            let slide = match (tag, name) {
                ("Button", "on-click") => false,
                ("Slider", "on-slide") => true,
                _ => return Err(format!("unsupported {name} on {tag}")),
            };
            let Some(c) = value.chars().next() else {
                return Err("empty event name".into());
            };
            if !c.is_ascii_uppercase()
                || value == "Self"
                || !value.chars().all(|c| c.is_ascii_alphanumeric() || c == '_')
            {
                return Err(format!("event name {value} must be a Rust enum variant"));
            }
            if self
                .events
                .insert(value.into(), slide)
                .is_some_and(|old| old != slide)
            {
                return Err(format!("conflicting event {value}"));
            }
            let (kind, arg, pass) = if slide {
                ("Slide", ", amount", "(*amount)")
            } else {
                ("Click", "", "")
            };
            let guard = if scoped {
                format!(
                    "::canto_canvas::compiler::row_keys(id, {id:?}).is_some_and(|keys| keys.len() == {})",
                    self.keyed.len()
                )
            } else {
                format!("id == {id:?}")
            };
            writeln!(self.arms,"::canto_canvas::ui::Action::{kind}(id{arg}) if {guard} => Some(Event::{value}{pass}),").unwrap();
        }
        let rules = self.sheet.matching(n);
        let disabled = n.has_attribute("disabled");
        let src = n.attribute("src").unwrap_or_default();
        let before = self.sheet.generated(n, true)?;
        let after = self.sheet.generated(n, false)?;
        let content = n.text().unwrap_or_default().trim();
        let split = !content.is_empty() && (before.is_some() || after.is_some());
        let text = self.text(if split { "" } else { content })?;
        for attr in n.attributes().filter(|a| metadata(a.name())) {
            writeln!(
                self.body,
                "attributes.push((nodes.len(),{:?},{:?}));",
                attr.name(),
                attr.value()
            )
            .unwrap();
        }
        if let Some(style) = n.attribute("style") {
            writeln!(self.body, "inline.push((nodes.len(),{style:?}));").unwrap();
        }
        writeln!(self.body,"nodes.push(::canto_canvas::compiler::CompiledNode {{ depth: {depth}, tag: {tag:?}, id: {runtime_id}.into(), src: {src:?}, disabled: {disabled}, text: {text}, rules: vec!{rules:?} }});").unwrap();
        if let Some((indices, text)) = before {
            self.synthetic_node(depth + 1, "::before", &indices, &format!("{text:?}.into()"));
        }
        if split {
            self.synthetic_node(depth + 1, "::text", &[], &self.text(content)?);
        }
        for child in n.children().filter(Node::is_element) {
            self.emit(child, depth + 1)?;
        }
        if let Some((indices, text)) = after {
            self.synthetic_node(depth + 1, "::after", &indices, &format!("{text:?}.into()"));
        }
        if each.is_some() {
            self.locals.pop();
            if key.is_some() {
                self.keyed.pop();
            }
            self.body.push_str("}\n");
        }
        if conditional.is_some() {
            self.body.push_str("}\n");
        }
        Ok(())
    }
}

pub fn generate<B: Backend>(template: Template, xml: String) -> Result<Generated, String> {
    generate_with::<B>(template, xml, &Bindings::default())
}
pub fn generate_with<B: Backend>(
    template: Template,
    xml: String,
    bindings: &Bindings,
) -> Result<Generated, String> {
    let doc = Document::parse(&xml).map_err(|e| e.to_string())?;
    if doc
        .descendants()
        .any(|n| n.has_attribute("if") || n.has_attribute("each"))
        && B::structural(template.css())?
    {
        return Err("structural CSS would change when if/each modifies the template".into());
    }
    if doc.descendants().any(|n| n.has_attribute("key"))
        && doc
            .descendants()
            .any(|n| n.attribute("id").is_some_and(|id| id.starts_with('@')))
    {
        return Err("IDs starting with @ are reserved in keyed views".into());
    }
    let (sheet, capacity) = B::validate(&doc, template.css(), template.dark())?;
    let mut code = Code::<B> {
        bindings,
        props: template.props(),
        rows: template.rows(),
        sheet,
        body: String::new(),
        arms: String::new(),
        updates: String::new(),
        initial: String::new(),
        locals: vec![],
        keyed: vec![],
        events: BTreeMap::new(),
    };
    let has_meta = doc
        .descendants()
        .any(|n| n.attributes().any(|a| metadata(a.name())));
    if has_meta {
        code.body.push_str("let mut attributes=Vec::new();\n");
    }
    let styled = doc.descendants().any(|node| node.has_attribute("style"));
    if styled {
        code.body.push_str("let mut inline = Vec::new();\n")
    }
    code.body.push_str(&bindings.derived);
    code.emit(doc.root_element(), 0)?;
    let derive = if bindings.defaults.is_empty() {
        "Default, Clone, PartialEq"
    } else {
        "Clone, PartialEq"
    };
    let mut rust = format!(
        "// Generated by Canto Canvas. Edit the .ui and .css sources.\n#[derive({derive})]\npub struct Props {{\n"
    );
    for (name, ty) in template.props() {
        if let Some(field_type) = bindings.field_types.get(name) {
            writeln!(rust, "    pub {name}: {field_type},").unwrap();
        } else if template.rows().contains_key(name) {
            writeln!(rust, "    pub {name}: Vec<{}>,", row_type(name)).unwrap();
        } else {
            writeln!(rust, "    pub {name}: {ty},").unwrap();
        }
    }
    for (name, fields) in template.rows() {
        if bindings.field_types.contains_key(name) {
            continue;
        }
        writeln!(rust,"}}\n#[allow(non_camel_case_types)]\n#[derive(Default, Clone, Debug, PartialEq)]\npub struct {} {{",row_type(name)).unwrap();
        for (field, ty) in fields {
            writeln!(rust, "    pub {field}: {ty},").unwrap();
        }
    }
    rust.push_str("}\n#[derive(Clone, Debug, PartialEq)]\npub enum Event {\n");
    for (event, slide) in &code.events {
        writeln!(rust, "    {event}{},", if *slide { "(f32)" } else { "" }).unwrap();
    }
    if code.arms.is_empty() {
        rust.push_str("}\npub fn event(_: &::canto_canvas::ui::Action) -> Option<Event> {None}\n");
    } else {
        writeln!(rust,"}}\npub fn event(action: &::canto_canvas::ui::Action) -> Option<Event> {{match action {{ {} _ => None }} }}",code.arms).unwrap();
    }
    writeln!(rust,"#[allow(clippy::vec_init_then_push, unused_variables)]\npub fn render(props: &Props) -> Result<::canto_canvas::ui::Ui,String> {{reconcile(props,None)}}\n#[allow(clippy::vec_init_then_push, unused_variables)]\npub fn reconcile(props: &Props, previous: Option<&::canto_canvas::ui::Ui>) -> Result<::canto_canvas::ui::Ui,String> {{\nlet mut nodes = Vec::with_capacity({});\n{}",capacity,code.body).unwrap();
    let constructor = if styled {
        "from_compiled_styled"
    } else {
        "from_compiled"
    };
    let extra = if styled { ",&inline" } else { "" };
    writeln!(rust, "let mut ui = ::canto_canvas::ui::Ui::{constructor}({:?},nodes{extra})?;\nif let Some(old) = previous {{ ui.inherit_state(old); }}", template.css()).unwrap();
    if has_meta {
        rust.push_str("ui.retain_metadata(&attributes)?;\n");
    }
    if let Some(dark) = template.dark() {
        writeln!(rust, "ui.set_dark({dark});").unwrap()
    }
    if code.initial.is_empty() {
        rust.push_str("Ok(ui)\n}\n");
    } else {
        writeln!(rust,"sync(props, &mut ui);\nOk(ui)\n}}\npub fn sync(props: &Props, ui: &mut ::canto_canvas::ui::Ui) {{\n{}}}", code.initial).unwrap();
        if code.updates.is_empty() {
            rust.push_str(
                "pub fn update(_: &mut Props, _: &::canto_canvas::ui::Action) -> bool { false }\n",
            );
        } else {
            writeln!(rust,"pub fn update(props: &mut Props, action: &::canto_canvas::ui::Action) -> bool {{\nmatch action {{ {} _ => return false }}\ntrue\n}}",code.updates).unwrap();
        }
    }
    if !bindings.defaults.is_empty() {
        rust.push_str("impl Default for Props { fn default()->Self { Self {\n");
        for prop in template.props().keys() {
            let init = bindings
                .defaults
                .get(prop)
                .map(String::as_str)
                .unwrap_or("Default::default()");
            writeln!(rust, "{prop}:{init},").unwrap();
        }
        rust.push_str("} } }\n");
    }
    if !bindings.handlers.is_empty() {
        rust.push_str(
            "pub fn dispatch(props:&mut Props,action:&::canto_canvas::ui::Action)->bool{\n",
        );
        if !code.initial.is_empty() {
            rust.push_str("let changed=update(props,action);\n");
        } else {
            rust.push_str("let changed=false;\n");
        }
        rust.push_str("match event(action){\n");
        for (event, body) in &bindings.handlers {
            if code.events.contains_key(event) {
                writeln!(rust, "Some(Event::{event})=>{{{body} true}},").unwrap();
            }
        }
        rust.push_str("_=>changed,} }\n");
    }
    rust.push_str(&bindings.declarations);
    let (css, dependencies) = template.into_sources();
    Ok(Generated {
        rust,
        template: xml,
        css,
        dependencies,
    })
}
