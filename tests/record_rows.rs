use canto_canvas::{
    compiler::{Program, compile, row_id},
    ui::Action,
};
use serde_json::json;

mod library {
    include!("keyed/library.rs.in");
}
const VIEW: &str = include_str!("../recipes/library/view.ui");
const CSS: &str = include_str!("../recipes/library/view.css");

#[test]
fn record_lists_match_generated_code_and_keep_identity() -> Result<(), String> {
    assert_eq!(
        compile(VIEW, CSS)?.rust,
        include_str!("keyed/library.rs.in")
    );
    let p = Program::parse(VIEW, CSS)?;
    let mut data: serde_json::Value =
        serde_json::from_str(include_str!("../recipes/library/view.props.json")).unwrap();
    let mut props = library::Props {
        details: true,
        books: data["books"]
            .as_array()
            .unwrap()
            .iter()
            .map(|b| library::BooksRow {
                id: b["id"].as_str().unwrap().into(),
                author: b["author"].as_str().unwrap().into(),
                title: b["title"].as_str().unwrap().into(),
                year: b["year"].as_u64().unwrap() as u32,
                reading: b["reading"].as_bool().unwrap(),
            })
            .collect(),
    };
    let mut native = library::render(&props)?;
    let mut interpreted = p.render(&data, None)?;
    let id = row_id("book", &["b1"]);
    for ui in [&mut native, &mut interpreted] {
        ui.get_mut(&id).unwrap().checked = true;
    }
    props.books.reverse();
    data["books"].as_array_mut().unwrap().reverse();
    props.books[3].title = "<&> π".into();
    data["books"][3]["title"] = json!("<&> π");
    let mut next = library::reconcile(&props, Some(&native))?;
    let mut runtime = p.render(&data, Some(&interpreted))?;
    for ui in [&mut next, &mut runtime] {
        ui.try_layout(740., 620.)?;
        assert!(ui.get(&id).unwrap().checked);
        assert_eq!(ui.get(&row_id("title", &["b1"])).unwrap().text, "<&> π");
    }
    assert_eq!(next.elements().len(), runtime.elements().len());
    for (a, b) in next.elements().iter().zip(runtime.elements()) {
        assert_eq!((&a.id, &a.text, a.bounds.y), (&b.id, &b.text, b.bounds.y));
    }
    let action = Action::Click("details".into());
    assert!(library::event(&action).is_none());
    assert!(library::update(&mut props, &action));
    assert!(p.dispatch(&runtime, &mut data, &action)?.changed);
    assert_eq!(data["details"], props.details);
    for key in [" ", "b1"] {
        props.books[0].id = key.into();
        data["books"][0]["id"] = json!(key);
        assert!(library::render(&props).is_err());
        assert!(p.render(&data, None).is_err());
    }
    Ok(())
}

#[test]
fn schema_validation_and_nested_record_events() -> Result<(), String> {
    let source = r#"<Component props="groups:strings">
    <Prop name="tasks" type="rows" fields="id:String,visible:bool,score:f32,count:u32"/>
    <Window><Row each="group in groups" key="group">
    <Button each="task in tasks" key="task.id" if="task.visible" id="pick" on-click="Pick">{group}: {task.count} / {task.score}</Button>
    </Row></Window></Component>"#;
    let p = Program::parse(source, "")?;
    let schema = p.props_schema();
    let item = &schema["properties"]["tasks"]["items"];
    assert_eq!(item["additionalProperties"], false);
    assert_eq!(item["required"].as_array().unwrap().len(), 4);
    assert_eq!(item["properties"]["count"]["minimum"], 0);
    let mut data = json!({"groups":["A"],"tasks":[
      {"id":"é:🙂","visible":true,"count":12,"score":0.125},
      {"id":"skip","visible":false,"count":0,"score":1.0}
    ]});
    let ui = p.render(&data, None)?;
    let id = row_id("pick", &["A", "é:🙂"]);
    assert_eq!(ui.get(&id).unwrap().text, "A: 12 / 0.125");
    assert!(ui.get(&row_id("pick", &["A", "skip"])).is_none());
    assert_eq!(
        p.dispatch(&ui, &mut data, &Action::Click(id))?
            .event
            .as_deref(),
        Some("Pick")
    );
    for (key, bad) in [
        ("score", json!(1e100)),
        ("visible", json!(1)),
        ("count", json!(-1)),
        ("id", json!(true)),
        ("extra", json!(false)),
    ] {
        let mut invalid = data.clone();
        invalid["tasks"][0][key] = bad;
        assert!(
            p.validate(&invalid)
                .unwrap_err()
                .contains(&format!("tasks[0].{key}"))
        );
    }
    data["tasks"][0].as_object_mut().unwrap().remove("id");
    assert!(p.validate(&data).unwrap_err().contains("tasks[0].id"));
    for (old, new) in [
        ("task.id", "task.count"),
        ("task.id", "group.id"),
        ("task.visible", "task.score"),
        ("{task.score}", "{task.bad}"),
        ("{task.score}", "{task}"),
        ("score:f32", "score:String,id:String"),
        ("score:f32", "score:Vec"),
        ("score:f32", "self:f32"),
    ] {
        assert!(compile(&source.replace(old, new), "").is_err(), "{new}");
    }
    Ok(())
}

mod levels {
    include!("keyed/levels.rs.in");
}

#[test]
fn bindings_target_the_current_record_across_reorder_and_removal() -> Result<(), String> {
    let view = include_str!("keyed/levels.ui");
    assert_eq!(compile(view, "")?.rust, include_str!("keyed/levels.rs.in"));
    let program = Program::parse(view, "")?;
    let mut data = json!({"groups":["A","B"],"tracks":[
        {"id":"π:1","name":"Intro","gain":0.25,"muted":true},
        {"id":"2","name":"Main","gain":0.125,"muted":false}]});
    let mut props = levels::Props {
        groups: vec!["A".into(), "B".into()],
        tracks: vec![
            levels::TracksRow {
                id: "π:1".into(),
                name: "Intro".into(),
                gain: 0.25,
                muted: true,
            },
            levels::TracksRow {
                id: "2".into(),
                name: "Main".into(),
                gain: 0.125,
                muted: false,
            },
        ],
    };
    let old = levels::render(&props)?;
    let old_json = program.render(&data, None)?;
    let mute = row_id("mute", &["A", "π:1"]);
    let gain = row_id("level", &["B", "π:1"]);
    for ui in [&old, &old_json] {
        assert!(ui.get(&mute).unwrap().checked);
        assert_eq!(ui.get(&gain).unwrap().value, 0.25);
    }
    props.tracks.reverse();
    data["tracks"].as_array_mut().unwrap().reverse();
    let click = Action::Click(mute.clone());
    let slide = Action::Slide(gain.clone(), 0.875);
    assert_eq!(levels::event(&click), Some(levels::Event::Mute));
    assert_eq!(levels::event(&slide), Some(levels::Event::Level(0.875)));
    for action in [&click, &slide] {
        assert!(levels::update(&mut props, action));
        assert!(program.dispatch(&old_json, &mut data, action)?.changed);
    }
    assert_eq!(data["tracks"][0]["gain"], 0.125);
    assert_eq!(props.tracks[0].gain, 0.125);
    assert!(!props.tracks[0].muted);
    assert_eq!(data["tracks"][1]["gain"], 0.875);
    assert_eq!(data["tracks"][1]["muted"], false);
    for ui in [
        levels::reconcile(&props, Some(&old))?,
        program.render(&data, Some(&old_json))?,
    ] {
        assert!(!ui.get(&mute).unwrap().checked);
        assert_eq!(ui.get(&gain).unwrap().value, 0.875);
        assert!(ui.get(&row_id("status", &["B", "π:1"])).is_none());
    }
    props.groups.pop();
    data["groups"] = json!(["A"]);
    assert!(!levels::update(&mut props, &slide));
    assert!(!program.dispatch(&old_json, &mut data, &slide)?.changed);
    props.tracks.pop();
    data["tracks"].as_array_mut().unwrap().pop();
    assert!(!levels::update(&mut props, &click));
    assert!(!program.dispatch(&old_json, &mut data, &click)?.changed);
    for bad in ["track.gain", "track.missing", "groups", "track.id"] {
        assert!(
            compile(
                &view.replace(
                    "bind-checked=\"track.muted\"",
                    &format!("bind-checked=\"{bad}\"")
                ),
                ""
            )
            .is_err()
        );
    }
    Ok(())
}
