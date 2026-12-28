//! Build-time .ui compiler. Generated functions construct the retained tree
//! directly and use precomputed selector matches. No XML parser runs at mount.
pub mod diagnostic;
pub mod recipes;
mod runtime;
pub mod schema;
use crate::{
    css::{serialize, tokens, trim},
    style::Sheet,
    ui::Ui,
};
use roxmltree::{Document, Node};
pub use runtime::{Dispatch, Program};
use std::{
    collections::BTreeMap,
    fmt::Write as _,
    fs,
    path::{Path, PathBuf},
};

/// Input to Ui::from_compiled. Generated files supply these in preorder.
#[doc(hidden)]
pub struct CompiledNode<'a> {
    pub depth: usize,
    pub tag: &'a str,
    pub id: std::borrow::Cow<'a, str>,
    pub src: &'a str,
    pub text: String,
    pub disabled: bool,
    pub rules: Vec<usize>,
}

/// Address a named control in a keyed loop. Supply outer keys first.
/// Length prefixes keep arbitrary UTF-8 and nested keys unambiguous.
pub fn row_id(id: &str, keys: &[&str]) -> String {
    let mut result = format!("@{}:{id}", id.len());
    for key in keys {
        write!(result, "{}:{key}", key.len()).unwrap();
    }
    result
}

/// Recover the row path of an event target for the given template ID.
pub fn row_keys<'a>(target: &'a str, id: &str) -> Option<Vec<&'a str>> {
    let mut tail = target.strip_prefix(&row_id(id, &[]))?;
    let mut keys = vec![];
    while !tail.is_empty() {
        let (len, data) = tail.split_once(':')?;
        let (key, rest) = data.split_at_checked(len.parse().ok()?)?;
        keys.push(key);
        tail = rest;
    }
    (!keys.is_empty()).then_some(keys)
}

#[doc(hidden)]
pub fn validate_keys(keys: &[String]) -> Result<(), String> {
    validate_row_keys(keys.iter().map(String::as_str))
}

#[doc(hidden)]
pub fn validate_row_keys<'a>(keys: impl Iterator<Item = &'a str>) -> Result<(), String> {
    let mut seen = std::collections::HashSet::with_capacity(keys.size_hint().0);
    for key in keys {
        if key.trim().is_empty() {
            return Err("empty row key".into());
        }
        if !seen.insert(key) {
            return Err(format!("duplicate row key {key:?}"));
        }
    }
    Ok(())
}

/// Rust source, expanded template and the files Cargo should watch.
pub struct Generated {
    pub rust: String,
    pub template: String,
    pub css: String,
    pub dependencies: Vec<PathBuf>,
}

fn identifier(name: &str) -> Result<(), String> {
    let mut chars = name.chars();
    let valid = chars.next().is_some_and(|c| c.is_ascii_lowercase())
        && chars.all(|c| c.is_ascii_alphanumeric() || c == '_');
    const RESERVED: &str = "as async await break const continue crate dyn else enum extern false fn for gen if impl in let loop match mod move mut pub ref return self static struct super trait true type unsafe use where while abstract become box do final macro override priv try typeof unsized virtual yield";
    if !valid || RESERVED.split_whitespace().any(|w| w == name) {
        return Err(format!("invalid binding name {name:?}"));
    }
    Ok(())
}

fn attr<'a>(n: Node<'a, '_>, name: &str) -> Result<&'a str, String> {
    n.attribute(name)
        .filter(|s| !s.is_empty())
        .ok_or_else(|| format!("<{}> needs {name}", n.tag_name().name()))
}

fn escape(text: &str) -> String {
    text.replace('&', "&amp;")
        .replace('<', "&lt;")
        .replace('>', "&gt;")
        .replace('"', "&quot;")
}

// Scope only the final compound of each selector. Slots retain their caller's
// scope. Restrict component styles to flat rules; global CSS can use at-rules.
fn scoped(css: &str, scope: usize) -> Result<String, String> {
    let parts = tokens(css)?;
    let mut left = trim(&parts);
    let mut out = String::new();
    while !left.is_empty() {
        let i = left
            .iter()
            .position(|p| p.raw == "{")
            .ok_or("expected style block")?;
        for selector in left[..i].split(|p| p.raw == ",") {
            let s = serialize(trim(selector));
            if s.starts_with('@') || s.is_empty() {
                return Err("use plain selectors inside <Style>".into());
            }
            let suffix = ["::before", "::after"]
                .into_iter()
                .find(|pseudo| s.ends_with(pseudo))
                .unwrap_or("");
            let selector = &s[..s.len() - suffix.len()];
            writeln!(
                out,
                "{selector}[data-canto=\"{scope}\"]{suffix}{{{}}}",
                serialize(&left[i].children)
            )
            .unwrap();
        }
        left = trim(&left[i + 1..]);
    }
    Ok(out)
}

#[derive(Default)]
struct Slots {
    prefix: String,
    aliases: BTreeMap<String, String>,
    declared: std::collections::BTreeSet<String>,
    default: String,
    named: BTreeMap<String, String>,
}

impl Slots {
    fn binding<'a>(&'a self, key: &'a str) -> &'a str {
        self.aliases.get(key).map_or(key, String::as_str)
    }
    fn text(&self, source: &str) -> String {
        let mut rest = source;
        let mut out = String::new();
        while let Some((before, tail)) = rest.split_once('{') {
            let Some((name, after)) = tail.split_once('}') else {
                break;
            };
            out.push_str(before);
            out.push('{');
            out.push_str(self.binding(name.trim()));
            out.push('}');
            rest = after;
        }
        out.push_str(rest);
        escape(&out)
    }
}

type RowTypes = BTreeMap<String, BTreeMap<String, String>>;

fn row_type(name: &str) -> String {
    format!("{}{}Row", name[..1].to_ascii_uppercase(), &name[1..])
}

fn scalar_type(ty: &str) -> bool {
    matches!(ty, "String" | "bool" | "i32" | "u32" | "usize" | "f32")
}

#[derive(Default)]
struct Template {
    rows: RowTypes,
    props: BTreeMap<String, String>,
    dependencies: Vec<PathBuf>,
    imports: Vec<PathBuf>,
    css: String,
    next_scope: usize,
    dark: Option<bool>,
}
impl Template {
    fn declare(
        &mut self,
        slots: &mut Slots,
        name: &str,
        ty: &str,
        fields: Option<&str>,
    ) -> Result<(), String> {
        identifier(name)?;
        if ty == "rows" {
            let mut row = BTreeMap::new();
            for field in fields
                .ok_or_else(|| format!("rows prop {name} needs fields"))?
                .split(',')
            {
                let (key, kind) = field
                    .split_once(':')
                    .ok_or("expected field:type in fields")?;
                let (key, kind) = (key.trim(), kind.trim());
                identifier(key)?;
                if !scalar_type(kind) {
                    return Err(format!("unsupported field type {kind} for {name}.{key}"));
                }
                if row.insert(key.to_owned(), kind.to_owned()).is_some() {
                    return Err(format!("duplicate field {name}.{key}"));
                }
            }
            let target = slots.binding(name);
            if let Some(old) = self.rows.get(target) {
                if old != &row {
                    return Err(format!("conflicting fields for {target}"));
                }
            } else {
                self.rows.insert(target.to_owned(), row);
            }
        } else if fields.is_some() {
            return Err("fields requires type=rows".into());
        }
        let ty = match ty {
            "strings" => "Vec<String>",
            "rows" | "Vec<String>" => ty,
            _ if scalar_type(ty) => ty,
            _ => return Err(format!("unsupported type {ty:?} for {name}")),
        };
        if !slots.declared.insert(name.into()) {
            return Err(format!("duplicate prop {name}"));
        }
        if let Some(parent) = slots.aliases.get(name) {
            if self.props.get(parent).map(String::as_str) != Some(ty) {
                return Err(format!("prop {name} requires parent {parent} of type {ty}"));
            }
            return Ok(());
        }
        if let Some(old) = self.props.insert(name.into(), ty.into())
            && (ty != old || self.imports.len() <= 1)
        {
            return Err(format!("conflicting prop {name}"));
        }
        Ok(())
    }
    fn file(&mut self, path: &Path, slots: &mut Slots) -> Result<String, String> {
        let path = path
            .canonicalize()
            .map_err(|e| format!("{}: {e}", path.display()))?;
        if self.imports.contains(&path) {
            return Err(format!("cyclic include {}", path.display()));
        }
        if self.imports.len() >= 32 {
            return Err("includes nested too deeply".into());
        }
        self.imports.push(path.clone());
        self.dependencies.push(path.clone());
        let src = fs::read_to_string(&path).map_err(|e| format!("{}: {e}", path.display()))?;
        let result = self
            .component(&src, slots)
            .map_err(|e| format!("{}: {e}", path.display()));
        self.imports.pop();
        result
    }
    fn component(&mut self, src: &str, slots: &mut Slots) -> Result<String, String> {
        let doc = Document::parse(src).map_err(|e| e.to_string())?;
        let mut root = doc.root_element();
        let mut scope = None;
        if root.tag_name().name() == "Component" {
            if let Some(name) = root.attribute("theme") {
                if self.imports.len() > 1 {
                    return Err("theme must be set by the top-level component".into());
                }
                let theme = crate::design::Theme::ALL
                    .into_iter()
                    .find(|theme| theme.name().eq_ignore_ascii_case(name))
                    .ok_or_else(|| format!("unknown theme {name}"))?;
                self.dark = Some(theme.is_dark());
                self.css = theme.stylesheet(&self.css);
            }
            if let Some(decls) = root.attribute("props") {
                for field in decls.split(',') {
                    let (name, ty) = field
                        .split_once(':')
                        .ok_or_else(|| format!("expected name:type in props, found {field:?}"))?;
                    self.declare(slots, name.trim(), ty.trim(), None)?;
                }
            }
            let mut body = None;
            for node in root.children().filter(Node::is_element) {
                match node.tag_name().name() {
                    "Prop" => {
                        self.declare(
                            slots,
                            attr(node, "name")?,
                            attr(node, "type")?,
                            node.attribute("fields"),
                        )?;
                    }
                    "Style" => {
                        let id = *scope.get_or_insert_with(|| {
                            self.next_scope += 1;
                            self.next_scope
                        });
                        self.css.push_str(&scoped(node.text().unwrap_or(""), id)?);
                    }
                    _ if body.is_none() => body = Some(node),
                    _ => return Err("a component needs one root element".into()),
                }
            }
            root = body.ok_or("empty component")?;
        }
        if let Some(name) = slots
            .aliases
            .keys()
            .find(|name| !slots.declared.contains(*name))
        {
            return Err(format!("unknown included prop {name}"));
        }
        self.expand(root, scope, slots)
    }
    fn expand(
        &mut self,
        n: Node<'_, '_>,
        scope: Option<usize>,
        slots: &mut Slots,
    ) -> Result<String, String> {
        if n.is_text() {
            return Ok(slots.text(n.text().unwrap_or("")));
        }
        if !n.is_element() {
            return Ok(String::new());
        }
        if n.ancestors().count() > 128 {
            return Err("template nested too deeply".into());
        }
        let tag = n.tag_name().name();
        if tag == "Slot" {
            if n.has_attribute("name") {
                if let Some(content) = slots.named.remove(attr(n, "name")?) {
                    return Ok(content);
                }
            } else if !slots.default.trim().is_empty() {
                return Ok(slots.default.clone());
            }
        }
        if tag == "Fill" {
            return Err("<Fill> must be a direct child of <Include>".into());
        }
        if tag == "Include" {
            let path = self
                .imports
                .last()
                .and_then(|p| p.parent())
                .ok_or("Include requires compile_file")?
                .join(attr(n, "src")?);
            let mut supplied = Slots {
                prefix: slots.prefix.clone(),
                ..Default::default()
            };
            if let Some(prefix) = n.attribute("prefix") {
                identifier(prefix)?;
                write!(supplied.prefix, "{prefix}-").unwrap();
            }
            for a in n.attributes() {
                if let Some(name) = a.name().strip_prefix("prop-") {
                    identifier(name)?;
                    identifier(a.value())?;
                    supplied
                        .aliases
                        .insert(name.into(), slots.binding(a.value()).into());
                }
            }
            for child in n.children() {
                if child.has_tag_name("Fill") {
                    let name = attr(child, "name")?;
                    let mut fill = String::new();
                    for item in child.children() {
                        fill.push_str(&self.expand(item, scope, slots)?);
                    }
                    if supplied.named.insert(name.into(), fill).is_some() {
                        return Err(format!("duplicate fill {name}"));
                    }
                } else {
                    supplied
                        .default
                        .push_str(&self.expand(child, scope, slots)?);
                }
            }
            let expanded = self.file(&path, &mut supplied)?;
            if let Some(name) = supplied.named.keys().next() {
                return Err(format!("unknown slot {name} in {}", path.display()));
            }
            return Ok(expanded);
        }
        let mut content = String::new();
        for child in n.children() {
            content.push_str(&self.expand(child, scope, slots)?)
        }
        if tag == "Slot" {
            return Ok(content);
        }
        let mut start = format!("<{tag}");
        if let Some(id) = scope {
            write!(start, " data-canto=\"{id}\"").unwrap()
        }
        for a in n.attributes() {
            if a.namespace().is_some() || a.name() == "data-canto" {
                return Err(format!("reserved attribute {}", a.name()));
            }
            let value = match a.name() {
                "id" if !a.value().is_empty() => format!("{}{}", slots.prefix, a.value()),
                "bind-value" | "bind-checked" => slots.binding(a.value()).to_owned(),
                "if" => slots.binding(a.value()).to_owned(),
                "each" => {
                    let (local, list) = a
                        .value()
                        .split_once(" in ")
                        .ok_or("expected each='item in list'")?;
                    if slots.aliases.iter().any(|(k, v)| local == k || local == v) {
                        return Err(format!("loop variable {local} shadows an included binding"));
                    }
                    format!("{local} in {}", slots.binding(list))
                }
                _ => a.value().to_owned(),
            };
            write!(start, " {}=\"{}\"", a.name(), escape(&value)).unwrap();
        }
        Ok(format!("{start}>{content}</{tag}>"))
    }
}

fn metadata(name: &str) -> bool {
    matches!(name, "role" | "alt" | "tabindex" | "draggable" | "dropzone")
        || name.starts_with("aria-")
}

// Ordered exactly like row_id's path. Loop expressions and key names
// have passed identifier and field validation by the time bindings use this.
struct LoopKey<'a> {
    local: &'a str,
    list: &'a str,
    field: Option<&'a str>,
}
fn loop_keys<'a>(n: Node<'a, '_>) -> Vec<LoopKey<'a>> {
    let mut path = n
        .ancestors()
        .filter_map(|node| {
            let (local, list) = node.attribute("each")?.split_once(" in ")?;
            let field = node
                .attribute("key")?
                .split_once('.')
                .map(|(_, field)| field);
            Some(LoopKey { local, list, field })
        })
        .collect::<Vec<_>>();
    path.reverse();
    path
}

struct Code<'a> {
    sheet: Sheet,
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
impl Code<'_> {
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
            if binding.contains('.') {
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
            self.prop(name, "bool")?;
            writeln!(self.body, "if props.{name} {{").unwrap();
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

// Dynamic siblings invalidate static selector indices. Examine selector
// tokens only, so arithmetic in calc() and quoted strings are unaffected.
fn structural(parts: &[crate::css::Part]) -> bool {
    parts.iter().any(|p| match p.raw.as_str() {
        "+" | "~" | "has(" | "empty" | "nth-child(" | "nth-last-child(" | "nth-of-type("
        | "nth-last-of-type(" | "first-child" | "last-child" | "only-child" | "first-of-type"
        | "last-of-type" | "only-of-type" => true,
        "{" | "is(" | "not(" | "where(" => structural(&p.children),
        _ => false,
    })
}

impl Template {
    fn generate(self, xml: String) -> Result<Generated, String> {
        let doc = Document::parse(&xml).map_err(|e| e.to_string())?;
        if doc
            .descendants()
            .any(|n| n.has_attribute("if") || n.has_attribute("each"))
            && structural(&tokens(&self.css)?)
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
        let mut ui = Ui::parse(&xml, &self.css)?;
        if let Some(dark) = self.dark {
            ui.set_dark(dark)
        }
        for [w, h] in [[360., 800.], [768., 1024.], [1160., 740.], [1920., 1080.]] {
            ui.try_layout(w, h)
                .map_err(|e| format!("layout {w}x{h}: {e}"))?;
        }
        let mut code = Code {
            props: &self.props,
            rows: &self.rows,
            sheet: Sheet::parse(&self.css)?,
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
        code.emit(doc.root_element(), 0)?;
        let mut rust = String::from(
            "// Generated by Canto Canvas. Edit the .ui and .css sources.\n#[derive(Default, Clone, PartialEq)]\npub struct Props {\n",
        );
        for (name, ty) in &self.props {
            if self.rows.contains_key(name) {
                writeln!(rust, "    pub {name}: Vec<{}>,", row_type(name)).unwrap();
            } else {
                writeln!(rust, "    pub {name}: {ty},").unwrap();
            }
        }
        for (name, fields) in &self.rows {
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
            rust.push_str(
                "}\npub fn event(_: &::canto_canvas::ui::Action) -> Option<Event> {None}\n",
            );
        } else {
            writeln!(rust,"}}\npub fn event(action: &::canto_canvas::ui::Action) -> Option<Event> {{match action {{ {} _ => None }} }}",code.arms).unwrap();
        }
        writeln!(rust,"#[allow(clippy::vec_init_then_push, unused_variables)]\npub fn render(props: &Props) -> Result<::canto_canvas::ui::Ui,String> {{reconcile(props,None)}}\n#[allow(clippy::vec_init_then_push, unused_variables)]\npub fn reconcile(props: &Props, previous: Option<&::canto_canvas::ui::Ui>) -> Result<::canto_canvas::ui::Ui,String> {{\nlet mut nodes = Vec::with_capacity({});\n{}",ui.elements().len(),code.body).unwrap();
        let constructor = if styled {
            "from_compiled_styled"
        } else {
            "from_compiled"
        };
        let extra = if styled { ",&inline" } else { "" };
        writeln!(rust, "let mut ui = ::canto_canvas::ui::Ui::{constructor}({:?},nodes{extra})?;\nif let Some(old) = previous {{ ui.inherit_state(old); }}", self.css).unwrap();
        if has_meta {
            rust.push_str("ui.retain_metadata(&attributes)?;\n");
        }
        if let Some(dark) = self.dark {
            writeln!(rust, "ui.set_dark({dark});").unwrap()
        }
        if code.initial.is_empty() {
            rust.push_str("Ok(ui)\n}\n");
        } else {
            writeln!(rust,"sync(props, &mut ui);\nOk(ui)\n}}\npub fn sync(props: &Props, ui: &mut ::canto_canvas::ui::Ui) {{\n{}}}", code.initial).unwrap();
            if code.updates.is_empty() {
                rust.push_str("pub fn update(_: &mut Props, _: &::canto_canvas::ui::Action) -> bool { false }\n");
            } else {
                writeln!(rust,"pub fn update(props: &mut Props, action: &::canto_canvas::ui::Action) -> bool {{\nmatch action {{ {} _ => return false }}\ntrue\n}}",code.updates).unwrap();
            }
        }
        Ok(Generated {
            rust,
            template: xml,
            css: self.css,
            dependencies: self.dependencies,
        })
    }
}

/// Compile a single self-contained template held in memory.
pub fn compile(view: &str, css: &str) -> Result<Generated, String> {
    let mut doc = Template {
        css: css.to_owned(),
        ..Template::default()
    };
    let xml = doc.component(view, &mut Slots::default())?;
    doc.generate(xml)
}
fn expand_file(view: &Path, style: &Path) -> Result<(Template, String), String> {
    let css = fs::read_to_string(style).map_err(|e| format!("{}: {e}", style.display()))?;
    let mut doc = Template {
        css,
        dependencies: vec![style.to_owned()],
        ..Template::default()
    };
    let xml = doc.file(view, &mut Slots::default())?;
    Ok((doc, xml))
}

/// Expand runtime components without generating or evaluating Rust.
pub(crate) fn live_component(
    view: &Path,
    style: &Path,
) -> Result<(String, String, Option<bool>), String> {
    let (doc, xml) = expand_file(view, style)?;
    if !doc.props.is_empty() {
        return Err("typed props require compile_file".into());
    }
    let parsed = Document::parse(&xml).map_err(|e| e.to_string())?;
    if parsed.descendants().any(|node| {
        node.attributes().any(|a| {
            matches!(a.name(), "if" | "each")
                || a.name().starts_with("bind-")
                || a.name().starts_with("on-")
        })
    }) {
        return Err("dynamic bindings require compile_file".into());
    }
    Ok((xml, doc.css, doc.dark))
}

/// Resolve includes relative to each containing .ui file.
pub fn compile_file(view: &Path, style: &Path) -> Result<Generated, String> {
    let (doc, xml) = expand_file(view, style)?;
    doc.generate(xml)
}
/// Build-script entry point. Returns every source path for Cargo's dependency list.
pub fn compile_to(view: &Path, style: &Path, output: &Path) -> Result<Vec<PathBuf>, String> {
    let generated = compile_file(view, style)?;
    if output.exists()
        && generated
            .dependencies
            .iter()
            .any(|p| p.canonicalize().ok() == output.canonicalize().ok())
    {
        return Err("output would overwrite an input file".into());
    }
    fs::write(output, generated.rust).map_err(|e| e.to_string())?;
    Ok(generated.dependencies)
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn compile_shapes_and_validate_bindings() {
        let source = r#"<Component>
            <Prop name="active" type="bool"/><Prop name="rows" type="Vec&lt;String&gt;"/>
            <Style>.row{height:20px}</Style>
            <Box><Text class="row" if="active" each="label in rows">First {label}</Text>
            <Button id="go" on-click="Start">Go</Button></Box></Component>"#;
        let view = compile(source, "").unwrap();
        assert!(view.rust.contains("for local_label in &props.rows"));
        assert!(view.rust.contains("if props.active"));
        assert!(view.rust.contains("Event::Start"));
        assert!(view.rust.contains("rules: vec![0]"));
        assert!(!view.rust.contains("Ui::parse"));
        assert!(compile(source, "Text+Text{width:100px}").is_err());
        assert!(compile(source, "Text{width:calc(1px + 2px)}").is_ok());
        let generated = compile(
            "<Text title='x'>Hello</Text>",
            "Text::before{content:attr(title)}",
        )
        .unwrap();
        assert!(generated.rust.contains("::before"));
        assert!(generated.rust.contains("::text"));
        for bad in [
            "<Text>{missing}</Text>",
            "<Box on-click='Go'/>",
            "<Button id='b' on-click='invalid'/>",
            "<Component><Prop name='type' type='bool'/><Text/></Component>",
            "<Component><Prop name='n' type='i32'/><Box><Text if='n'/></Box></Component>",
            "<Component><Prop name='rows' type='Vec&lt;String&gt;'/><Box><Text each='x in rows' id='dup'/></Box></Component>",
        ] {
            assert!(compile(bad, "").is_err(), "{bad}");
        }
    }

    #[test]
    fn scoped_includes_preserve_slot_ownership_and_reject_cycles() {
        let folder = std::env::temp_dir().join(format!("canto-compiler-{}", std::process::id()));
        fs::create_dir(&folder).unwrap();
        let (a, b, c) = (
            folder.join("main.ui"),
            folder.join("panel.ui"),
            folder.join("main.css"),
        );
        fs::write(&a,"<Component><Style>Text{color:red}</Style><Box><Include src='panel.ui'><Text id='child'>Title</Text></Include></Box></Component>").unwrap();
        fs::write(&b,"<Component><Style>Text{color:blue}</Style><Box><Text id='inner'>Body</Text><Slot/></Box></Component>").unwrap();
        fs::write(&c, "").unwrap();
        let result = compile_file(&a, &c).unwrap();
        assert_eq!(result.dependencies.len(), 3);
        let ui = Ui::parse(&result.template, &result.css).unwrap();
        assert_eq!(ui.computed(2)["color"], "blue");
        assert_eq!(ui.computed(3)["color"], "red");
        fs::write(&b, "<Component><Style>Text{color:blue}</Style><Box><Slot name='title'/><Slot/><Slot name='footer'><Text>Fallback</Text></Slot></Box></Component>").unwrap();
        fs::write(&a, "<Component><Style>Text{color:red}</Style><Include src='panel.ui'><Fill name='title'><Text>Title</Text></Fill><Text>Body</Text></Include></Component>").unwrap();
        let result = compile_file(&a, &c).unwrap();
        let ui = Ui::parse(&result.template, &result.css).unwrap();
        assert_eq!(ui.elements()[1].text, "Title");
        assert_eq!(ui.computed(1)["color"], "red");
        assert_eq!(ui.elements()[2].text, "Body");
        assert_eq!(ui.elements()[3].text, "Fallback");
        assert_eq!(ui.computed(3)["color"], "blue");
        for fill in [
            "<Fill name='unknown'/>",
            "<Fill name='title'/><Fill name='title'/>",
        ] {
            fs::write(&a, format!("<Include src='panel.ui'>{fill}</Include>")).unwrap();
            assert!(compile_file(&a, &c).is_err());
        }
        fs::write(&a, "<Include src='panel.ui'/>").unwrap();
        fs::write(&b, "<Include src='main.ui'/>").unwrap();
        assert!(compile_file(&a, &c).err().unwrap().contains("cyclic"));
        for path in [a, b, c] {
            fs::remove_file(path).unwrap();
        }
        fs::remove_dir(folder).unwrap();
    }
    #[test]
    fn two_way_bindings_are_typed_and_keep_existing_events() {
        let source = "<Component><Prop name='gain' type='f32'/><Prop name='mute' type='bool'/><Box><Slider id='g' bind-value='gain' on-slide='Gain'/><Button id='m' bind-checked='mute'/></Box></Component>";
        let rust = compile(source, "").unwrap().rust;
        for statement in [
            "control.value = props.gain",
            "control.checked = props.mute",
            "props.gain = *amount",
            "props.mute = !props.mute",
            "Event::Gain",
        ] {
            assert!(rust.contains(statement));
        }
        assert!(
            compile(
                &source.replace("bind-value='gain'", "bind-value='mute'"),
                ""
            )
            .is_err()
        );
        assert!(compile(&source.replace("bind-checked", "bind-value"), "").is_err());
    }

    #[test]
    fn typed_stream_rejects_invalid_depth_and_late_rule_indices() {
        let node = |depth, rules| CompiledNode {
            tag: "Box",
            id: "".into(),
            src: "",
            disabled: false,
            text: String::new(),
            depth,
            rules,
        };
        assert!(Ui::from_compiled("", vec![node(1, vec![])]).is_err());
        assert!(Ui::from_compiled("", vec![node(0, vec![1])]).is_err());
        let mut ui =
            Ui::from_compiled("Box{height:36px}", vec![node(0, vec![0]), node(1, vec![0])])
                .unwrap();
        ui.try_layout(200., 200.).unwrap();
        assert_eq!(ui.elements()[1].bounds.h, 36.);
    }
}
