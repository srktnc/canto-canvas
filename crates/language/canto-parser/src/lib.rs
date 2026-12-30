//! Canto markup parsing and expansion without a runtime or Rust emitter.
use roxmltree::{Document, Node};
use std::{
    collections::BTreeMap,
    fmt::Write as _,
    fs,
    path::{Path, PathBuf},
};
/// Style and validation hooks for a compiler host. Return the matching rules
/// in cascade order, and generated content for the indicated pseudo-element.
pub trait Backend: Sized {
    fn scoped(css: &str, scope: usize) -> Result<String, String>;
    fn theme(name: &str, css: &str) -> Result<(bool, String), String>;
    fn structural(css: &str) -> Result<bool, String>;
    /// Validate the expanded view and return the expected node capacity.
    fn validate(doc: &Document<'_>, css: &str, dark: Option<bool>)
    -> Result<(Self, usize), String>;
    fn matching(&self, node: Node<'_, '_>) -> Vec<usize>;
    fn generated(
        &self,
        node: Node<'_, '_>,
        before: bool,
    ) -> Result<Option<(Vec<usize>, String)>, String>;
}

pub fn identifier(name: &str) -> Result<(), String> {
    let mut chars = name.chars();
    let valid = chars.next().is_some_and(|c| c.is_ascii_lowercase())
        && chars.all(|c| c.is_ascii_alphanumeric() || c == '_');
    const RESERVED: &str = "as async await break const continue crate dyn else enum extern false fn for gen if impl in let loop match mod move mut pub ref return self static struct super trait true type unsafe use where while abstract become box do final macro override priv try typeof unsized virtual yield";
    if !valid || RESERVED.split_whitespace().any(|w| w == name) {
        return Err(format!("invalid binding name {name:?}"));
    }
    Ok(())
}

pub fn attr<'a>(n: Node<'a, '_>, name: &str) -> Result<&'a str, String> {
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

pub type RowTypes = BTreeMap<String, BTreeMap<String, String>>;

fn scalar_type(ty: &str) -> bool {
    matches!(ty, "String" | "bool" | "i32" | "u32" | "usize" | "f32")
}

#[derive(Default)]
pub struct Template {
    rows: RowTypes,
    props: BTreeMap<String, String>,
    dependencies: Vec<PathBuf>,
    imports: Vec<PathBuf>,
    sources: Option<BTreeMap<PathBuf, String>>,
    css: String,
    next_scope: usize,
    dark: Option<bool>,
}
impl Template {
    /// Recover the final stylesheet and include paths after consuming the template.
    pub fn into_sources(self) -> (String, Vec<PathBuf>) {
        (self.css, self.dependencies)
    }

    pub fn props(&self) -> &BTreeMap<String, String> {
        &self.props
    }
    pub fn rows(&self) -> &RowTypes {
        &self.rows
    }
    pub fn css(&self) -> &str {
        &self.css
    }
    pub fn dark(&self) -> Option<bool> {
        self.dark
    }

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
    fn file<B: Backend>(&mut self, path: &Path, slots: &mut Slots) -> Result<String, String> {
        let path = if self.sources.is_some() {
            if self.dependencies.len() >= 64
                || path
                    .components()
                    .any(|c| !matches!(c, std::path::Component::Normal(_)))
            {
                return Err("invalid or excessive project include".into());
            }
            path.to_owned()
        } else {
            path.canonicalize()
                .map_err(|e| format!("{}: {e}", path.display()))?
        };
        if self.imports.contains(&path) {
            return Err(format!("cyclic include {}", path.display()));
        }
        if self.imports.len() >= 32 {
            return Err("includes nested too deeply".into());
        }
        self.imports.push(path.clone());
        self.dependencies.push(path.clone());
        let src = match &self.sources {
            Some(files) => files
                .get(&path)
                .ok_or_else(|| format!("unapproved project source {}", path.display()))?
                .clone(),
            None => fs::read_to_string(&path).map_err(|e| format!("{}: {e}", path.display()))?,
        };
        let result = self
            .component::<B>(&src, slots)
            .map_err(|e| format!("{}: {e}", path.display()));
        self.imports.pop();
        result
    }
    fn component<B: Backend>(&mut self, src: &str, slots: &mut Slots) -> Result<String, String> {
        let doc = Document::parse(src).map_err(|e| e.to_string())?;
        let mut root = doc.root_element();
        let mut scope = None;
        if root.tag_name().name() == "Component" {
            if let Some(name) = root.attribute("theme") {
                if self.imports.len() > 1 {
                    return Err("theme must be set by the top-level component".into());
                }
                let (dark, css) = B::theme(name, &self.css)?;
                self.dark = Some(dark);
                self.css = css;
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
                        self.css
                            .push_str(&B::scoped(node.text().unwrap_or(""), id)?);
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
        self.expand::<B>(root, scope, slots)
    }
    fn expand<B: Backend>(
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
                        fill.push_str(&self.expand::<B>(item, scope, slots)?);
                    }
                    if supplied.named.insert(name.into(), fill).is_some() {
                        return Err(format!("duplicate fill {name}"));
                    }
                } else {
                    supplied
                        .default
                        .push_str(&self.expand::<B>(child, scope, slots)?);
                }
            }
            let expanded = self.file::<B>(&path, &mut supplied)?;
            if let Some(name) = supplied.named.keys().next() {
                return Err(format!("unknown slot {name} in {}", path.display()));
            }
            return Ok(expanded);
        }
        let mut content = String::new();
        for child in n.children() {
            content.push_str(&self.expand::<B>(child, scope, slots)?)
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

pub fn metadata(name: &str) -> bool {
    matches!(name, "role" | "alt" | "tabindex" | "draggable" | "dropzone")
        || name.starts_with("aria-")
}

// Ordered exactly like row_id's path. Loop expressions and key names
// have passed identifier and field validation by the time bindings use this.
pub struct LoopKey<'a> {
    pub local: &'a str,
    pub list: &'a str,
    pub field: Option<&'a str>,
}
pub fn loop_keys<'a>(n: Node<'a, '_>) -> Vec<LoopKey<'a>> {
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

pub fn expand<B: Backend>(view: &str, css: &str) -> Result<(Template, String), String> {
    let mut doc = Template {
        css: css.into(),
        ..Template::default()
    };
    let xml = doc.component::<B>(view, &mut Slots::default())?;
    Ok((doc, xml))
}
/// Expand a file against an alternate stylesheet without touching the source.
pub fn expand_with_style<B: Backend>(
    view: &Path,
    css: String,
) -> Result<(Template, String), String> {
    let mut doc = Template {
        css,
        ..Template::default()
    };
    let xml = doc.file::<B>(view, &mut Slots::default())?;
    Ok((doc, xml))
}
/// Resolve includes exclusively against an explicit in-memory file set.
/// Paths are relative to the collection root. Absolute and parent paths are rejected.
pub fn expand_sources<B: Backend>(
    entry: &Path,
    css: String,
    sources: BTreeMap<PathBuf, String>,
) -> Result<(Template, String), String> {
    let mut doc = Template {
        css,
        sources: Some(sources),
        ..Default::default()
    };
    let xml = doc.file::<B>(entry, &mut Slots::default())?;
    Ok((doc, xml))
}
pub fn expand_file<B: Backend>(view: &Path, style: &Path) -> Result<(Template, String), String> {
    let css = fs::read_to_string(style).map_err(|e| format!("{}: {e}", style.display()))?;
    let mut doc = Template {
        css,
        dependencies: vec![style.to_owned()],
        ..Template::default()
    };
    let xml = doc.file::<B>(view, &mut Slots::default())?;
    Ok((doc, xml))
}

/// Expand runtime components without generating or evaluating Rust.
pub fn live_component<B: Backend>(
    view: &Path,
    style: &Path,
) -> Result<(String, String, Option<bool>), String> {
    let (doc, xml) = expand_file::<B>(view, style)?;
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
