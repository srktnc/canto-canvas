//! Build-time .ui compiler. Generated functions construct the retained tree
//! directly and use precomputed selector matches. No XML parser runs at mount.
pub mod diagnostic;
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

pub use canto_compiler::{
    CompiledNode, Generated, row_id, row_keys, validate_keys, validate_row_keys,
};
use canto_compiler::{RowTypes, Template, loop_keys, metadata};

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

impl canto_compiler::Backend for Sheet {
    fn scoped(css: &str, scope: usize) -> Result<String, String> {
        scoped(css, scope)
    }
    fn theme(name: &str, css: &str) -> Result<(bool, String), String> {
        let theme = crate::design::Theme::ALL
            .into_iter()
            .find(|theme| theme.name().eq_ignore_ascii_case(name))
            .ok_or_else(|| format!("unknown theme {name}"))?;
        Ok((theme.is_dark(), theme.stylesheet(css)))
    }
    fn structural(css: &str) -> Result<bool, String> {
        Ok(structural(&tokens(css)?))
    }
    fn validate(
        doc: &Document<'_>,
        css: &str,
        dark: Option<bool>,
    ) -> Result<(Self, usize), String> {
        let mut ui = Ui::parse(doc.input_text(), css)?;
        if let Some(dark) = dark {
            ui.set_dark(dark)
        }
        for [w, h] in [[360., 800.], [768., 1024.], [1160., 740.], [1920., 1080.]] {
            ui.try_layout(w, h)
                .map_err(|e| format!("layout {w}x{h}: {e}"))?;
        }
        Ok((Sheet::parse(css)?, ui.elements().len()))
    }
    fn matching(&self, n: Node<'_, '_>) -> Vec<usize> {
        Sheet::matching(self, n)
    }
    fn generated(
        &self,
        n: Node<'_, '_>,
        before: bool,
    ) -> Result<Option<(Vec<usize>, String)>, String> {
        Sheet::generated(self, n, before)
    }
}

/// Compile a single self-contained template held in memory.
pub fn compile(view: &str, css: &str) -> Result<Generated, String> {
    canto_compiler::compile::<Sheet>(view, css)
}
/// Compile the single-component RJX markup subset with the standard CSS backend.
pub fn compile_rjx(source: &str) -> Result<Generated, String> {
    canto_rjx::compile::<Sheet>(source)
}
/// Resolve includes relative to each containing .ui file.
pub fn compile_file(view: &Path, css: &Path) -> Result<Generated, String> {
    canto_compiler::compile_file::<Sheet>(view, css)
}
/// Build-script entry point. Returns all Cargo dependencies.
pub fn compile_to(view: &Path, css: &Path, output: &Path) -> Result<Vec<PathBuf>, String> {
    canto_compiler::compile_to::<Sheet>(view, css, output)
}
pub(crate) fn live_component(
    view: &Path,
    style: &Path,
) -> Result<(String, String, Option<bool>), String> {
    canto_compiler::live_component::<Sheet>(view, style)
}

#[test]
fn rjx_props_events_and_scoped_css_use_the_regular_backend() {
    let result=compile_rjx(r#"component Welcome { prop title: String; view { <div class="card"><span>{title}</span><button id="save" on-click="Save">Save</button></div> } style { .card { padding: 8px; } } }"#).unwrap();
    assert!(result.rust.contains("pub title: String"));
    assert!(result.rust.contains("Event::Save"));
    assert!(result.css.contains("data-canto"));
    assert!(compile_rjx("component Card {view { <span>{missing}</span> }}").is_err());
}

/// Lower an explicit in-memory library of RJX components with scoped styles.
pub fn compile_rjx_components(
    entry: &str,
    sources: &BTreeMap<String, String>,
) -> Result<Generated, String> {
    canto_rjx::compile_components::<Sheet>(entry, sources)
}
#[test]
fn rjx_components_bind_typed_inputs() {
    let sources = BTreeMap::from([
        (
            "Page".into(),
            "component Page{prop title:String;view{<div><Card label={title} prefix='top'/></div>}}"
                .into(),
        ),
        (
            "Card".into(),
            "component Card{prop label:String;view{<span id='value'>{label}</span>}}".into(),
        ),
    ]);
    let generated = compile_rjx_components("Page", &sources).unwrap();
    assert!(generated.rust.contains("props.title"));
    assert!(generated.template.contains("top-value"));
}

/// Compile one RJX component with an external scoped base style.
pub fn compile_rjx_styled(source: &str, css: &str) -> Result<Generated, String> {
    canto_rjx::compile_styled::<Sheet>(source, css)
}
#[test]
fn rjx_inline_style_follows_external_scope() {
    let g = compile_rjx_styled(
        "component A {view {<span>ok</span>} style {Text {width: 12px}}}",
        "Text {width: 90px}",
    )
    .unwrap();
    assert!(g.css.contains("data-canto"));
    assert!(g.css.find("90px").unwrap() < g.css.find("12px").unwrap());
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

#[test]
fn rjx_expression_and_list_use_native_generation() {
    let src = r#"component List {
        prop items: Vec<String>;
        prop progress:f32;
        view {<ul><span>{progress + 0.5}</span>for item in &items { <li key={item}><span>{item}</span></li> }</ul>}
    }"#;
    let generated = compile_rjx(src).unwrap();
    assert!(generated.rust.contains("props.progress + 0.5f32"));
    assert!(generated.rust.contains("validate_keys(&props.items)"));
    assert!(generated.rust.contains("local_item.to_string()"));
}

#[test]
fn rjx_named_and_default_slots_preserve_parent_identity() {
    let sources=BTreeMap::from([
        ("Page".into(),"component Page {prop title:String;view{<Window><Card><Fill name='label'><span id='label'>{title}</span></Fill><button id='close'>Close</button></Card></Window>}}".into()),
        ("Card".into(),"component Card {view{<div><Slot name='label'><span>Fallback</span></Slot><Slot/></div>}}".into())
    ]);
    let generated = compile_rjx_components("Page", &sources).unwrap();
    assert!(!generated.template.contains("Fallback"));
    assert!(generated.template.contains("close"));
    assert!(generated.rust.contains("props.title"));
}
