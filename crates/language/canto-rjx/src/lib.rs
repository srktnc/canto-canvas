//! Lower a single RJX markup component to ordinary Canto XML and scoped CSS.
//! Bindings are parsed as a typed expression subset. Never run arbitrary source.
use canto_compiler::Bindings;
use canto_compiler::{Backend, Generated, vocabulary::TAGS};
use std::{collections::BTreeMap, fmt::Write};
mod ast;
mod expr;
mod resource;
mod types;
mod view;

#[derive(Default)]
struct Model {
    records: BTreeMap<String, BTreeMap<String, String>>,
    enums: std::collections::BTreeSet<String>,
    components: std::collections::BTreeSet<String>,
    methods: BTreeMap<String, String>,
    click_count: usize,
    states: std::collections::BTreeSet<String>,
    types: BTreeMap<String, String>,
    bindings: Bindings,
}

fn block(value: &str) -> Result<&str, String> {
    value
        .trim()
        .strip_prefix('{')
        .and_then(|v| v.strip_suffix('}'))
        .map(str::trim)
        .ok_or_else(|| "expected an RJX block enclosed by braces".into())
}
fn escape(value: &str) -> String {
    value
        .replace('&', "&amp;")
        .replace('<', "&lt;")
        .replace('>', "&gt;")
        .replace('"', "&quot;")
}
fn render(
    model: &mut Model,
    node: roxmltree::Node<'_, '_>,
    out: &mut String,
    directive: &str,
) -> Result<(), String> {
    if node.is_text() {
        let value = node.text().unwrap_or("");
        if !value.trim().is_empty()
            && node
                .parent_element()
                .is_some_and(|p| p.children().any(|n| n.is_element()))
        {
            return Err("wrap text in a span and use Canto attributes for conditions".into());
        }
        out.push_str(&escape(&model.interpolate(value)?));
        return Ok(());
    }
    if !node.is_element() {
        return Ok(());
    }
    let tag = match node.tag_name().name() {
        "div" | "section" | "main" | "ul" | "li" => "Box",
        "span" | "h1" => "Text",
        "button" => "Button",
        "Slot" | "Fill" => {
            if !directive.is_empty()
                || node
                    .attributes()
                    .any(|a| a.name() != "name" || a.namespace().is_some())
            {
                return Err("slots accept only a name".into());
            }
            let tag = node.tag_name().name();
            if tag == "Fill"
                && (!node
                    .parent_element()
                    .is_some_and(|p| model.components.contains(p.tag_name().name()))
                    || !node.has_attribute("name"))
            {
                return Err("named Fill must be a child of a component".into());
            }
            write!(out, "<{tag}").unwrap();
            if let Some(name) = node.attribute("name") {
                canto_parser::identifier(name)?;
                write!(out, " name=\"{name}\"").unwrap();
            }
            out.push('>');
            children(model, node, out)?;
            write!(out, "</{tag}>").unwrap();
            return Ok(());
        }
        "Component" | "Include" | "Style" | "Prop" => {
            return Err("RJX expects a native view element".into());
        }
        tag if TAGS.contains(&tag) => tag,
        custom if model.components.contains(custom) => {
            if !directive.is_empty() {
                return Err(
                    "wrap composed components in an ordinary element for branches or loops".into(),
                );
            }
            write!(out, "<Include src=\"{custom}.ui\"").unwrap();
            for attr in node.attributes() {
                let field = attr.name();
                canto_parser::identifier(field)?;
                let value = attr.value();
                canto_parser::identifier(value)?;
                if field == "prefix" {
                    write!(out, " prefix=\"{value}\"").unwrap();
                } else if !model.types.contains_key(value)
                    || model.bindings.expressions.contains_key(value)
                {
                    return Err(format!("unknown component input {value}"));
                } else {
                    write!(out, " prop-{field}=\"{value}\"").unwrap();
                }
            }
            if node.has_children() {
                out.push('>');
                children(model, node, out)?;
                out.push_str("</Include>");
            } else {
                out.push_str("/>");
            }
            return Ok(());
        }
        unknown => return Err(format!("unsupported RJX element {unknown:?}")),
    };
    write!(out, "<{tag}{directive}").unwrap();
    for attr in node.attributes() {
        if attr.namespace().is_some() {
            return Err("namespaced attributes are unsupported".into());
        }
        if let Some(kind) = attr.name().strip_prefix("bind-") {
            let field = attr.value();
            let expected = match (tag, kind) {
                ("Slider", "value") => "f32",
                ("Button", "checked") => "bool",
                _ => return Err(format!("unsupported binding {} on {tag}", attr.name())),
            };
            if !node.has_attribute("id")
                || !model.states.contains(field)
                || model.types[field] != expected
            {
                return Err(format!(
                    "{} requires id and mutable {expected} state",
                    attr.name()
                ));
            }
        }
        if attr.name() == "rjx-click" {
            if tag != "Button" || node.has_attribute("on-click") {
                return Err("@click requires a Button with no on-click".into());
            }
            model.click_count += 1;
            let number = model.click_count;
            if !node.has_attribute("id") {
                write!(out, " id=\"rjx-button-{number}\"").unwrap();
            }
            let value = attr.value();
            let event = if value.starts_with(|c: char| c.is_ascii_uppercase()) {
                if value.starts_with("RjxClick") {
                    return Err("reserved RJX event".into());
                }
                value.to_string()
            } else {
                let statements = if let Some(body) = model.methods.get(value) {
                    body.clone()
                } else {
                    model.assign(value)?
                };
                let event = format!("RjxClick{number}");
                model.bindings.handlers.insert(event.clone(), statements);
                event
            };
            write!(out, " on-click=\"{}\"", escape(&event)).unwrap();
            continue;
        }
        if attr.name() == "on-click" && attr.value().starts_with("RjxClick") {
            return Err("reserved RJX event".into());
        }
        write!(out, " {}=\"{}\"", attr.name(), escape(attr.value())).unwrap();
    }
    out.push('>');
    children(model, node, out)?;
    write!(out, "</{tag}>").unwrap();
    Ok(())
}
/// Lower required scalar props, a view and an optional scoped style.
pub fn lower(source: &str) -> Result<String, String> {
    parse(source).map(|(xml, _)| xml)
}
fn parse(source: &str) -> Result<(String, Model), String> {
    parse_with(source, Default::default())
}
fn parse_with(
    source: &str,
    components: std::collections::BTreeSet<String>,
) -> Result<(String, Model), String> {
    let mut model = Model {
        components,
        ..Default::default()
    };
    let header = source
        .trim()
        .strip_prefix("component")
        .filter(|v| v.starts_with(char::is_whitespace))
        .ok_or("expected component Name")?;
    let (name, _) = header.split_once('{').ok_or("missing component block")?;
    let body = block(&header[name.len()..])?;
    let name = name.trim();
    if !name.starts_with(|c: char| c.is_ascii_uppercase())
        || !name.chars().all(|c| c.is_ascii_alphanumeric() || c == '_')
    {
        return Err("expected an uppercase component name".into());
    }
    let mut out = String::from("<Component>");
    let mut rest = model.declarations(body)?;
    let mut resources = Vec::new();
    while let Some((keyword, next)) = rest
        .split_once(char::is_whitespace)
        .filter(|(k, _)| matches!(*k, "prop" | "state" | "resource"))
    {
        let (field, remaining) = next.split_once(';').ok_or("expected prop name: type;")?;
        let (key, kind) = field.split_once(':').ok_or("expected prop name: type;")?;
        let key = key.trim();
        canto_parser::identifier(key)?;
        let (kind, init) = kind
            .split_once('=')
            .map_or((kind.trim(), None), |(ty, s)| (ty.trim(), Some(s.trim())));
        if keyword == "resource" {
            resources.push((key.to_owned(), kind.to_owned()));
            for (suffix, ty) in [("loading", "bool"), ("error", "String")] {
                let field = format!("{key}_{suffix}");
                model.emit_field(&field, ty, &mut out)?;
                if model.types.insert(field.clone(), ty.into()).is_some() {
                    return Err(format!("duplicate field {field}"));
                }
            }
        }
        if keyword == "state" {
            if init.is_none() {
                return Err(format!("state {key} needs an initializer"));
            }
            model.states.insert(key.into());
        }
        if let Some(value) = init {
            model
                .bindings
                .defaults
                .insert(key.into(), expr::literal(kind, value)?);
        }
        model.emit_field(key, kind, &mut out)?;
        if model.types.insert(key.into(), kind.into()).is_some() {
            return Err(format!("duplicate field {key}"));
        }
        rest = remaining.trim_start();
    }
    model.resource_adapter(&resources);
    while let Some(item) = rest.strip_prefix("computed ") {
        let (declaration, remaining) = item.split_once(';').ok_or("computed needs a semicolon")?;
        let (key, expression) = declaration
            .split_once('=')
            .ok_or("expected computed name = expression")?;
        let key = key.trim();
        canto_parser::identifier(key)?;
        if model.types.contains_key(key) {
            return Err(format!("duplicate field {key}"));
        }
        let (rust, ty) = ast::Expr::parse(expression, 0)?.lower(&model, None)?;
        let local = format!("rjx_computed_{key}");
        let init = if ty == "String" {
            format!("({rust}).to_owned()")
        } else {
            rust
        };
        writeln!(model.bindings.derived, "let {local} = {init};").unwrap();
        model.bindings.expressions.insert(key.into(), local.clone());
        if ty == "bool" {
            model.bindings.predicates.insert(key.into(), local);
        }
        model.types.insert(key.into(), ty);
        rest = remaining.trim_start();
    }
    while let Some(method) = rest.strip_prefix("fn ") {
        let (head, body) = method.split_once('{').ok_or("missing method body")?;
        let (body, remaining) = body.split_once('}').ok_or("unclosed method body")?;
        let name = head
            .trim()
            .strip_suffix("(&mut self)")
            .ok_or("expected fn name(&mut self)")?
            .trim();
        canto_parser::identifier(name)?;
        if model
            .methods
            .insert(name.into(), model.assign(body.trim())?)
            .is_some()
        {
            return Err(format!("duplicate method {name}"));
        }
        rest = remaining.trim_start();
    }
    if model.methods.contains_key("on_mount") || model.methods.contains_key("on_unmount") {
        let mount = model.methods.remove("on_mount").unwrap_or_default();
        let unmount = model.methods.remove("on_unmount").unwrap_or_default();
        writeln!(
            model.bindings.declarations,
            r#"
#[derive(Default)]
pub struct Lifecycle {{ mounted: bool }}
impl Lifecycle {{
    pub fn is_mounted(&self)->bool{{self.mounted}}
    #[allow(unused_variables)]
    pub fn mount(&mut self, props:&mut Props)->bool{{
        if self.mounted{{return false;}}
        {mount}
        self.mounted=true; true
    }}
    #[allow(unused_variables)]
    pub fn unmount(&mut self, props:&mut Props)->bool{{
        if !self.mounted{{return false;}}
        {unmount}
        self.mounted=false; true
    }}
}}"#
        )
        .unwrap();
    }
    let content = block(
        rest.strip_prefix("view")
            .ok_or("expected view block after props")?,
    )?;
    // Closing braces in bindings and quoted strings are part of the XML.
    // Only split directly after a complete root, before a style declaration.
    let mut view = content;
    for (at, _) in content.match_indices('}') {
        if !content[..at].ends_with('>') && !content[..at].trim_end().ends_with('>') {
            continue;
        }
        if let Some(css) = content[at + 1..].trim_start().strip_prefix("style") {
            let styles = css.trim().strip_prefix('{').ok_or("expected style block")?;
            write!(out, "<Style>{}</Style>", escape(styles)).unwrap();
            view = &content[..at];
            break;
        }
    }
    let normalized = view::attributes(view)?;
    let xml = roxmltree::Document::parse_with_options(
        &normalized,
        roxmltree::ParsingOptions {
            nodes_limit: 100_000,
            ..Default::default()
        },
    )
    .map_err(|e| format!("RJX view: {e}"))?;
    if xml
        .descendants()
        .any(|n| n.ancestors().take(129).count() > 128)
    {
        return Err("RJX view exceeds 128 levels".into());
    }
    render(&mut model, xml.root_element(), &mut out, "")?;
    out.push_str("</Component>");
    Ok((out, model))
}
/// Use the host's existing CSS and binding validation before emitting Rust.
pub fn compile<B: Backend>(source: &str) -> Result<Generated, String> {
    compile_styled::<B>(source, "")
}
/// Append external CSS to the component's scoped style, with no implicit file access.
pub fn compile_styled<B: Backend>(source: &str, css: &str) -> Result<Generated, String> {
    let (mut xml, model) = parse(source)?;
    if !css.trim().is_empty() {
        xml.insert_str(
            "<Component>".len(),
            &format!("<Style>{}</Style>", escape(css)),
        );
    }
    let (template, expanded) = canto_compiler::expand::<B>(&xml, "")?;
    template.generate_with::<B>(expanded, &model.bindings)
}

#[test]
fn state_has_typed_initial_value() {
    let (_,model)=parse("component A { prop active:bool = false; state count:i32 = 4; view {<span>{count}</span>} }").unwrap();
    assert!(model.states.contains("count"));
    assert_eq!(model.bindings.defaults["count"], "4");
    assert!(lower("component A { state count:i32 = true; view {<span/>} }").is_err());
}

fn children(
    model: &mut Model,
    parent: roxmltree::Node<'_, '_>,
    out: &mut String,
) -> Result<(), String> {
    let mut directive = String::new();
    let mut inverse = None;
    let mut seen = false;
    for child in parent.children() {
        if child.is_element() {
            if directive.starts_with(" each=") && !child.has_attribute("key") {
                return Err("RJX for requires a key on each repeated child".into());
            }
            render(model, child, out, &directive)?;
            seen = true;
            continue;
        }
        if !child.is_text() {
            continue;
        }
        let mut text = child.text().unwrap_or_default().trim();
        if text.is_empty() {
            continue;
        }
        if !directive.is_empty() {
            if !seen {
                return Err("expected an element in RJX block".into());
            }
            text = text
                .strip_prefix('}')
                .ok_or("expected } after RJX block")?
                .trim();
            directive.clear();
            if let Some(rest) = text.strip_prefix("else") {
                if rest.trim() != "{" {
                    return Err("expected else block".into());
                }
                directive = inverse.take().ok_or("unexpected else")?;
                seen = false;
                continue;
            }
            inverse = None;
            if text.is_empty() {
                continue;
            }
        }
        if let Some(loop_header) = text.strip_prefix("for ").and_then(|s| s.strip_suffix('{')) {
            let (item, list) = loop_header
                .trim()
                .split_once(" in ")
                .ok_or("expected for item in &items")?;
            let list = list.trim_start_matches('&');
            canto_parser::identifier(item)?;
            if !model.types.get(list).is_some_and(|t| t.starts_with("Vec<")) {
                return Err(format!("expected Vec<String> prop {list}"));
            }
            directive = format!(" each=\"{item} in {list}\"");
            seen = false;
        } else if let Some(condition) = text.strip_prefix("if ").and_then(|s| s.strip_suffix('{')) {
            let condition = condition.trim();
            let name = condition.strip_prefix('!').unwrap_or(condition);
            if model.types.get(name).map(String::as_str) != Some("bool") {
                return Err(format!("{name} must be declared as bool"));
            }
            let positive = format!(" if=\"{name}\"");
            let negative = format!(" if=\"!{name}\"");
            let access = model
                .bindings
                .predicates
                .get(name)
                .cloned()
                .unwrap_or_else(|| format!("props.{name}"));
            model
                .bindings
                .predicates
                .insert(format!("!{name}"), format!("!{access}"));
            let (yes, no) = if name == condition {
                (positive, negative)
            } else {
                (negative, positive)
            };
            directive = yes;
            inverse = Some(no);
            seen = false;
        } else {
            render(model, child, out, "")?;
        }
    }
    if directive.is_empty() {
        Ok(())
    } else {
        Err("unclosed RJX block".into())
    }
}
#[test]
fn branches_validate_booleans_and_resolve_else() {
    let xml=lower("component A { state ok: bool=true; view {<div>if ok { <span>A</span> } else { <span>B</span> }</div>} }").unwrap();
    assert!(xml.contains("if=\"ok\""));
    assert!(xml.contains("if=\"!ok\""));
    assert!(lower("component A {view {<div>if bad { <span/> }</div>}}").is_err());
}

#[test]
fn keyed_loops_use_native_identity() {
    let src = r#"component A {prop items: Vec<String>; view {<ul>for item in &items {<li key={item}><span>{item}</span></li>}</ul>}}"#;
    let xml = lower(src).unwrap();
    assert!(xml.contains("each=\"item in items\" key=\"item\""));
    assert!(lower(&src.replace("key={item}", "")).is_err());
}

/// Compile explicitly supplied components, keyed by component name. No disk reads.
pub fn compile_components<B: Backend>(
    entry: &str,
    sources: &BTreeMap<String, String>,
) -> Result<Generated, String> {
    if !sources.contains_key(entry) {
        return Err(format!("missing component {entry}"));
    }
    let names: std::collections::BTreeSet<_> = sources.keys().cloned().collect();
    let mut files = BTreeMap::new();
    let mut bindings = Bindings::default();
    for (name, source) in sources {
        let (xml, model) = parse_with(source, names.clone())?;
        if source
            .trim()
            .strip_prefix("component")
            .and_then(|s| s.split_once('{'))
            .map(|(n, _)| n.trim())
            != Some(name.as_str())
        {
            return Err(format!("component name does not match {name}"));
        }
        if name == entry {
            bindings = model.bindings;
        } else if !model.bindings.declarations.is_empty()
            || !model.bindings.handlers.is_empty()
            || !model.bindings.expressions.is_empty()
            || !model.bindings.predicates.is_empty()
            || !model.bindings.defaults.is_empty()
        {
            return Err("child components require direct property bindings".into());
        }
        files.insert(std::path::PathBuf::from(format!("{name}.ui")), xml);
    }
    let (template, xml) = canto_compiler::expand_sources::<B>(
        std::path::Path::new(&format!("{entry}.ui")),
        String::new(),
        files,
    )?;
    template.generate_with::<B>(xml, &bindings)
}
#[test]
fn component_inputs_are_bound_and_prefixed() {
    let (xml, _) = parse_with(
        "component A{prop label:String; view {<Card title={label} prefix='first'/>}}",
        ["Card".to_string()].into_iter().collect(),
    )
    .unwrap();
    assert!(xml.contains("<Include src=\"Card.ui\" prop-title=\"label\" prefix=\"first\"/>"));
}

#[test]
fn counter_handlers_are_typed_and_props_are_read_only() {
    let (_, model) = parse(include_str!("../Counter.rjx")).unwrap();
    assert_eq!(model.bindings.handlers["RjxClick1"], "props.count += 1;");
    assert_eq!(model.bindings.handlers["RjxClick2"], "props.count = 0;");
    assert!(lower("component A{prop n:i32;view{<button @click={n += 1}/>}}").is_err());
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn maps_aliases_and_preserves_escaped_values() {
        let markup = lower(include_str!("../Welcome.rjx")).unwrap();
        assert!(markup.contains("<Box class=\"card\">"));
        assert!(markup.contains("<Text>{title}</Text>"));
        assert!(markup.contains("<Style>"));
        let escaped = lower("component A { view { <span>A &amp; B</span> }}").unwrap();
        assert!(escaped.contains("A &amp; B"));
    }
    #[test]
    fn rejects_unimplemented_syntax_and_extra_roots() {
        for bad in [
            "component A {state a:i32;view{<span/>}}",
            "component A{view{<Foo/>}}",
            "component A{view{<div/><span/>}}",
            "component A{view{<button @click={save}/>}}",
        ] {
            assert!(lower(bad).is_err());
        }
    }
}

#[test]
fn ordered_computations_are_immutable_and_typed() {
    let source = "component A{state n:i32=1; computed total=(n+2)*3; computed show=total>3; view{<div>if show {<span>{total}</span>}</div>}}";
    let (_, m) = parse(source).unwrap();
    assert!(m.bindings.derived.contains("rjx_computed_total > 3"));
    assert_eq!(m.bindings.predicates["!show"], "!rjx_computed_show");
    assert!(lower(&source.replace("n+2", "total+2")).is_err());
    assert!(m.assign("total=3").is_err());
}

#[test]
fn controlled_inputs_require_mutable_fields_and_ids() {
    let src = "component A {state x:f32=0.25;state on:bool=false;view{<div><Slider id='gain' bind:value={x}/><button id='mute' bind:checked={on}>Mute</button></div>}}";
    let xml = lower(src).unwrap();
    assert!(xml.contains("bind-value=\"x\""));
    assert!(lower(&src.replace("state x", "prop x")).is_err());
    assert!(lower(&src.replace("checked={on}", "checked={x}")).is_err());
}

#[test]
fn hooks_are_not_ordinary_handlers() {
    let src =
        "component A {state n:i32=0;fn on_mount(&mut self){n+=1;}view{<button id='a'>Hi</button>}}";
    let (_, model) = parse(src).unwrap();
    assert!(model.bindings.declarations.contains("if self.mounted"));
    assert!(lower(&src.replace("id='a'", "id='a' @click={on_mount}")).is_err());
}

#[test]
fn reject_orphan_fill() {
    assert!(lower("component A {view{<div><Fill name='body'/></div>}}").is_err());
}
