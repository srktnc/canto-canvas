//! Build-time .ui compiler. Generated functions construct the retained tree
//! directly and use precomputed selector matches. No XML parser runs at mount.
use crate::{
    css::{serialize, tokens, trim},
    style::Sheet,
    ui::Ui,
};
use roxmltree::{Document, Node};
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
    pub id: &'a str,
    pub src: &'a str,
    pub text: String,
    pub disabled: bool,
    pub rules: Vec<usize>,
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
struct Template {
    props: BTreeMap<String, String>,
    dependencies: Vec<PathBuf>,
    imports: Vec<PathBuf>,
    css: String,
    next_scope: usize,
}
impl Template {
    fn file(&mut self, path: &Path, slot: &str) -> Result<String, String> {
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
            .component(&src, slot)
            .map_err(|e| format!("{}: {e}", path.display()));
        self.imports.pop();
        result
    }
    fn component(&mut self, src: &str, slot: &str) -> Result<String, String> {
        let doc = Document::parse(src).map_err(|e| e.to_string())?;
        let mut root = doc.root_element();
        let mut scope = None;
        if root.tag_name().name() == "Component" {
            let mut body = None;
            for node in root.children().filter(Node::is_element) {
                match node.tag_name().name() {
                    "Prop" => {
                        let name = attr(node, "name")?;
                        let ty = attr(node, "type")?;
                        identifier(name)?;
                        if !matches!(
                            ty,
                            "String" | "i32" | "u32" | "usize" | "f32" | "bool" | "Vec<String>"
                        ) {
                            return Err(format!("unsupported type {ty:?} for {name}"));
                        }
                        if let Some(old) = self.props.insert(name.into(), ty.into())
                            && (ty != old || self.imports.len() <= 1)
                        {
                            return Err(format!("conflicting prop {name}"));
                        }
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
        self.expand(root, scope, slot)
    }
    fn expand(
        &mut self,
        n: Node<'_, '_>,
        scope: Option<usize>,
        slot: &str,
    ) -> Result<String, String> {
        if n.is_text() {
            return Ok(escape(n.text().unwrap_or("")));
        }
        if !n.is_element() {
            return Ok(String::new());
        }
        if n.ancestors().count() > 128 {
            return Err("template nested too deeply".into());
        }
        let tag = n.tag_name().name();
        if tag == "Slot" && !slot.trim().is_empty() {
            return Ok(slot.to_owned());
        }
        let mut content = String::new();
        for child in n.children() {
            content.push_str(&self.expand(child, scope, slot)?)
        }
        if tag == "Slot" {
            return Ok(content);
        }
        if tag == "Include" {
            let path = self
                .imports
                .last()
                .and_then(|p| p.parent())
                .ok_or("Include requires compile_file")?
                .join(attr(n, "src")?);
            return self.file(&path, &content);
        }
        let mut start = format!("<{tag}");
        if let Some(id) = scope {
            write!(start, " data-canto=\"{id}\"").unwrap()
        }
        for a in n.attributes() {
            if a.namespace().is_some() || a.name() == "data-canto" {
                return Err(format!("reserved attribute {}", a.name()));
            }
            write!(start, " {}=\"{}\"", a.name(), escape(a.value())).unwrap();
        }
        Ok(format!("{start}>{content}</{tag}>"))
    }
}

struct Code<'a> {
    sheet: Sheet,
    props: &'a BTreeMap<String, String>,
    locals: Vec<String>,
    events: BTreeMap<String, bool>,
    arms: String,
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
            if self.locals.iter().any(|s| s == binding) {
                write!(args, ",local_{binding}").unwrap();
            } else {
                match self.props.get(binding).map(String::as_str) {
                    None => return Err(format!("unknown text binding {binding}")),
                    Some("Vec<String>") => return Err(format!("use each for {binding}")),
                    Some(_) => write!(args, ",props.{binding}").unwrap(),
                }
            }
            rest = after;
        }
        if rest.contains('}') {
            return Err("unmatched }".into());
        }
        fmt.push_str(rest);
        Ok(format!("format!({fmt:?}{args})"))
    }
    fn synthetic_node(&mut self, depth: usize, tag: &str, rules: &[usize], text: &str) {
        writeln!(self.body,"nodes.push(::canto_canvas::compiler::CompiledNode {{ depth: {depth}, tag: {tag:?}, id: \"\", src: \"\", disabled: false, text: {text}, rules: vec!{rules:?} }});").unwrap();
    }
    fn emit(&mut self, n: Node<'_, '_>, depth: usize) -> Result<(), String> {
        let tag = n.tag_name().name();
        let id = n.attribute("id").unwrap_or_default();
        let conditional = n.attribute("if");
        let each = n.attribute("each");
        if depth == 0 && (conditional.is_some() || each.is_some()) {
            return Err("component roots cannot be conditional or repeated".into());
        }
        if let Some(name) = conditional {
            self.prop(name, "bool")?;
            writeln!(self.body, "if props.{name} {{").unwrap();
        }
        if let Some(expr) = each {
            let (item, list) = expr
                .split_once(" in ")
                .ok_or("use each=\"item in items\"")?;
            identifier(item)?;
            self.prop(list, "Vec<String>")?;
            writeln!(self.body, "for local_{item} in &props.{list} {{").unwrap();
            self.locals.push(item.to_owned());
        }
        if !self.locals.is_empty() && !id.is_empty() {
            return Err(format!("repeated id {id} is ambiguous"));
        }
        for a in n.attributes() {
            let name = a.name();
            let value = a.value();
            if value.contains(['{', '}']) {
                return Err(format!("only text accepts bindings; invalid {name}"));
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
            writeln!(self.arms,"::canto_canvas::ui::Action::{kind}(id{arg}) if id == {id:?} => Some(Event::{value}{pass}),").unwrap();
        }
        let rules = self.sheet.matching(n);
        let disabled = n.has_attribute("disabled");
        let src = n.attribute("src").unwrap_or_default();
        let before = self.sheet.generated(n, true)?;
        let after = self.sheet.generated(n, false)?;
        let content = n.text().unwrap_or_default().trim();
        let split = !content.is_empty() && (before.is_some() || after.is_some());
        let text = self.text(if split { "" } else { content })?;
        writeln!(self.body,"nodes.push(::canto_canvas::compiler::CompiledNode {{ depth: {depth}, tag: {tag:?}, id: {id:?}, src: {src:?}, disabled: {disabled}, text: {text}, rules: vec!{rules:?} }});").unwrap();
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
        let mut ui = Ui::parse(&xml, &self.css)?;
        ui.try_layout(1160., 740.)?;
        let mut code = Code {
            props: &self.props,
            sheet: Sheet::parse(&self.css)?,
            body: String::new(),
            arms: String::new(),
            locals: vec![],
            events: BTreeMap::new(),
        };
        code.emit(doc.root_element(), 0)?;
        let mut rust = String::from(
            "// Generated by Canto Canvas. Edit the .ui and .css sources.\n#[derive(Default, Clone)]\npub struct Props {\n",
        );
        for (name, ty) in &self.props {
            writeln!(rust, "    pub {name}: {ty},").unwrap();
        }
        rust.push_str("}\n#[derive(Clone, Debug, PartialEq)]\npub enum Event {\n");
        for (event, slide) in &code.events {
            writeln!(rust, "    {event}{},", if *slide { "(f32)" } else { "" }).unwrap();
        }
        writeln!(rust,"}}\npub fn event(action: &::canto_canvas::ui::Action) -> Option<Event> {{match action {{ {} _ => None }} }}",code.arms).unwrap();
        writeln!(rust,"#[allow(clippy::vec_init_then_push, unused_variables)]\npub fn render(props: &Props) -> Result<::canto_canvas::ui::Ui,String> {{\nlet mut nodes = Vec::with_capacity({});\n{}::canto_canvas::ui::Ui::from_compiled({:?},nodes)\n}}",ui.elements().len(),code.body,self.css).unwrap();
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
    let xml = doc.component(view, "")?;
    doc.generate(xml)
}
/// Resolve includes relative to each containing .ui file.
pub fn compile_file(view: &Path, style: &Path) -> Result<Generated, String> {
    let css = fs::read_to_string(style).map_err(|e| format!("{}: {e}", style.display()))?;
    let mut doc = Template {
        css,
        dependencies: vec![style.to_owned()],
        ..Template::default()
    };
    let xml = doc.file(view, "")?;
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
        fs::write(&b, "<Include src='main.ui'/>").unwrap();
        assert!(compile_file(&a, &c).err().unwrap().contains("cyclic"));
        for path in [a, b, c] {
            fs::remove_file(path).unwrap();
        }
        fs::remove_dir(folder).unwrap();
    }
    #[test]
    fn typed_stream_rejects_invalid_depth_and_late_rule_indices() {
        let node = |depth, rules| CompiledNode {
            tag: "Box",
            id: "",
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
