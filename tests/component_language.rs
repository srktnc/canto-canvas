use canto_canvas::compiler::compile;
#[test]
fn compact_props_are_the_same_typed_contract() {
    let compact = r#"<Component props="name:String, active:bool, items:strings"><Window><Text if="active">{name}</Text><Text each="item in items">{item}</Text></Window></Component>"#;
    let full=compact.replace(r#"<Component props="name:String, active:bool, items:strings">"#,r#"<Component><Prop name="name" type="String"/><Prop name="active" type="bool"/><Prop name="items" type="Vec&lt;String&gt;"/>"#);
    assert_eq!(
        compile(compact, "").unwrap().rust,
        compile(&full, "").unwrap().rust
    );
    for bad in ["x:bool,x:u32", "x", "x:unknown", "fn:String", "x:bool,"] {
        assert!(
            compile(
                &format!("<Component props='{bad}'><Window/></Component>"),
                ""
            )
            .is_err()
        );
    }
}

#[test]
fn independent_includes_remap_props_without_rewriting_slot_content() {
    use canto_canvas::compiler::compile_file;
    use std::fs;
    let dir = std::env::temp_dir().join(format!("canto-instance-{}", std::process::id()));
    fs::create_dir_all(&dir).unwrap();
    let main = dir.join("main.ui");
    let style = dir.join("style.css");
    fs::write(&style, "").unwrap();
    fs::write(dir.join("part.ui"),"<Component props='name:String, flag:bool'><Box><Button id='toggle' bind-checked='flag'>{name}</Button><Slot/></Box></Component>").unwrap();
    let source = "<Component props='a:String,b:String,left:bool,right:bool'><Window><Include src='part.ui' prefix='one' prop-name='a' prop-flag='left'><Text>{b}</Text></Include><Include src='part.ui' prefix='two' prop-name='b' prop-flag='right'/></Window></Component>";
    fs::write(&main, source).unwrap();
    let view = compile_file(&main, &style).unwrap();
    assert!(
        view.template
            .contains("id=\"one-toggle\" bind-checked=\"left\">{a}</Button><Text>{b}</Text>")
    );
    assert!(
        view.template
            .contains("id=\"two-toggle\" bind-checked=\"right\">{b}")
    );
    assert!(!view.rust.contains("pub name:"));
    for bad in [
        "prop-flag='a'",
        "prop-unknown='left'",
        "prop-flag='missing'",
    ] {
        fs::write(&main, source.replace("prop-flag='left'", bad)).unwrap();
        assert!(compile_file(&main, &style).is_err());
    }
    fs::remove_dir_all(dir).unwrap();
}

#[test]
fn runtime_program_tracks_signals_and_rejects_bad_snapshots() {
    use canto_canvas::{compiler::Program, prelude::*};
    use serde_json::json;
    let prog = Program::parse(
        "<Component props='title:String,n:u32'><Text id='msg'>{title} {n}</Text></Component>",
        "",
    )
    .unwrap();
    let state = signal(json!({"title":"<Box/>","n":1}));
    let input = state.clone();
    let mut view = prog.mount(move || input.get(), Events::default()).unwrap();
    assert_eq!(view.ui.get("msg").unwrap().text, "<Box/> 1");
    state.set(json!({"title":"broken","n":-1}));
    assert!(view.try_sync().is_err());
    assert_eq!(view.ui.get("msg").unwrap().text, "<Box/> 1");
    state.set(json!({"title":"ready","n":2}));
    assert!(view.try_sync().unwrap());
    assert_eq!(view.ui.get("msg").unwrap().text, "ready 2");
}

#[test]
fn two_way_runtime_bindings_override_old_controls_and_keep_named_events() {
    use canto_canvas::{compiler::Program, ui::Action};
    use serde_json::json;
    let program=Program::parse("<Component props='gain:f32,mute:bool'><Window><Slider id='level' bind-value='gain' on-slide='Adjust'/><Button id='toggle' bind-checked='mute'/></Window></Component>","").unwrap();
    let mut data = json!({"gain":0.5,"mute":true});
    let ui = program.render(&data, None).unwrap();
    assert!(ui.get("toggle").unwrap().checked);
    let event = program
        .dispatch(&ui, &mut data, &Action::Slide("level".into(), 0.25))
        .unwrap();
    assert_eq!(event.event.as_deref(), Some("Adjust"));
    assert!(event.changed);
    program
        .dispatch(&ui, &mut data, &Action::Click("toggle".into()))
        .unwrap();
    assert!(
        program
            .dispatch(&ui, &mut data, &Action::Slide("level".into(), f32::NAN))
            .is_err()
    );
    let next = program.render(&data, Some(&ui)).unwrap();
    assert!(!next.get("toggle").unwrap().checked);
    assert_eq!(next.get("level").unwrap().value, 0.25);
}

mod styled {
    include!("inline/view.rs.in");
}
#[test]
fn inline_rules_follow_expansion_in_both_engines() -> Result<(), String> {
    use canto_canvas::compiler::Program;
    use canto_canvas::ui::Action;
    let (xml, css) = (
        include_str!("inline/view.ui"),
        include_str!("inline/view.css"),
    );
    assert_eq!(compile(xml, css)?.rust, include_str!("inline/view.rs.in"));
    assert!(styled::event(&Action::Click("after".into())).is_none());
    let program = Program::parse(xml, css)?;
    for rows in [vec![], vec!["First".to_owned(), "Second".into()]] {
        let data = serde_json::json!({"rows":rows});
        for mut ui in [
            styled::render(&styled::Props { rows })?,
            program.render(&data, None)?,
        ] {
            ui.try_layout(160., 160.)?;
            assert_eq!(ui.get("after").unwrap().bounds.h, 12.);
            for row in &ui.elements()[1..ui.elements().len() - 1] {
                assert_eq!((row.bounds.w, row.bounds.h), (37., 21.));
            }
        }
    }
    Ok(())
}

#[test]
fn root_theme_controls_media_and_tokens_after_replacement() -> Result<(), String> {
    use canto_canvas::compiler::Program;
    let css = ":root{--cc-space:22px} Box{width:var(--cc-space);height:8px} @media(prefers-color-scheme:light){Box{height:12px}}";
    let template = |theme: &str| {
        format!("<Component theme='{theme}'><Window><Box id='item'/></Window></Component>")
    };
    let mut old = None;
    for (name, height) in [
        ("dark", 8.),
        ("light", 12.),
        ("glass", 8.),
        ("minimal", 12.),
    ] {
        let program = Program::parse(&template(name), css)?;
        let mut ui = program.render(&serde_json::json!({}), old.as_ref())?;
        ui.try_layout(300., 100.)?;
        let r = ui.get("item").unwrap().bounds;
        assert_eq!((r.w, r.h), (22., height), "{name}");
        old = Some(ui);
    }
    assert!(compile(&template("unknown"), css).is_err());
    Ok(())
}

#[test]
fn responsive_validation_reaches_narrow_only_errors() {
    let css = "@media(max-width:400px){Box{width:invalid}}";
    let err = compile("<Window><Box/></Window>", css).err().unwrap();
    assert!(err.contains("360x800"), "{err}");
}

#[test]
fn typed_reload_retries_after_a_data_mismatch_without_touching_live_state() -> Result<(), String> {
    use canto_canvas::{compiler::Program, prelude::*};
    use std::fs;
    let dir = std::env::temp_dir().join(format!("canto-live-props-{}", std::process::id()));
    fs::create_dir_all(&dir).unwrap();
    let view = dir.join("main.ui");
    let style = dir.join("app.css");
    fs::write(&view, "<Button id='save'>Save</Button>").unwrap();
    fs::write(&style, "Button{height:24px}").unwrap();
    let mut program = Program::load(&view, &style)?;
    let mut ui = program.render(&serde_json::json!({}), None)?;
    ui.try_layout(240., 180.)?;
    ui.set_checked("save", true);
    Events::default().focus(&mut ui, "save");
    fs::write(
        &view,
        "<Component props='label:String'><Button id='save'>{label}</Button></Component>",
    )
    .unwrap();
    assert!(
        program
            .reload(&view, &style, &serde_json::json!({}), &mut ui)
            .is_err()
    );
    assert!(program.props().is_empty());
    assert_eq!(ui.get("save").unwrap().text, "Save");
    let data = serde_json::json!({"label":"Kaydet"});
    assert!(program.reload(&view, &style, &data, &mut ui)?);
    assert_eq!(ui.focused_id(), Some("save"));
    assert!(ui.get("save").unwrap().checked);
    assert_eq!(ui.get("save").unwrap().text, "Kaydet");
    assert!(!program.reload(&view, &style, &data, &mut ui)?);
    fs::remove_dir_all(dir).unwrap();
    Ok(())
}

#[test]
fn native_app_dispatches_two_way_click_to_model_and_label() -> Result<(), String> {
    use canto_canvas::{compiler::Program, prelude::*};
    let program = Program::parse(
        "<Component props='mute:bool'><Window><Button id='mute' bind-checked='mute'>Muted {mute}</Button></Window></Component>",
        "Button{height:40px}",
    )?;
    let model = signal(serde_json::json!({"mute":false}));
    let mut app = program.app(model.clone()).size(200, 120).build()?;
    app.events.pointer(&mut app.ui, 12., 12., Pointer::Down);
    app.events.pointer(&mut app.ui, 12., 12., Pointer::Up);
    assert_eq!(model.get()["mute"], true);
    assert!(app.try_sync()?);
    assert_eq!(app.ui.get("mute").unwrap().text, "Muted true");
    assert!(app.ui.get("mute").unwrap().checked);
    Ok(())
}
