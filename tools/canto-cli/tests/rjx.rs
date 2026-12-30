mod counter {
    include!("fixtures/counter.rs.in");
}
#[test]
fn generated_counter_is_current_and_dispatches_once() {
    use canto_canvas::ui::Action;
    use counter::*;
    let source = include_str!("../../../crates/language/canto-rjx/Counter.rjx");
    assert_eq!(
        canto_canvas::compiler::compile_rjx(source).unwrap().rust,
        include_str!("fixtures/counter.rs.in")
    );
    let mut props = Props::default();
    assert_eq!(props.count, 0);
    for _ in 0..2 {
        assert!(dispatch(&mut props, &Action::Click("inc".into())));
    }
    assert_eq!(render(&props).unwrap().get("value").unwrap().text, "2");
    assert_eq!(render(&props).unwrap().get("value").unwrap().text, "2");
    assert_eq!(props.count, 2);
    assert!(dispatch(&mut props, &Action::Click("reset".into())));
    assert_eq!(props.count, 0);
    assert!(dispatch(&mut props, &Action::Click("toggle".into())));
    assert!(render(&props).unwrap().get("hidden").is_some());
}

#[test]
fn json_check_reports_a_binding_and_does_not_write_output() {
    use std::{fs, process::Command};
    let path = std::env::temp_dir().join(format!("rjx-check-{}.rjx", std::process::id()));
    for value in ["{title}", "{missing}"] {
        let source = format!("component A {{prop title:String; view {{<span>{value}</span>}}}}");
        fs::write(&path, &source).unwrap();
        let output = Command::new(env!("CARGO_BIN_EXE_canto"))
            .arg("check")
            .arg(&path)
            .arg("--json")
            .output()
            .unwrap();
        let result: serde_json::Value = serde_json::from_slice(&output.stdout).unwrap();
        assert_eq!(output.status.success(), value == "{title}");
        assert_eq!(result["ok"], output.status.success());
        if !output.status.success() {
            assert_eq!(result["diagnostics"][0]["code"], "RJX_BINDING");
        }
        assert_eq!(fs::read_to_string(&path).unwrap(), source);
    }
    fs::remove_file(path).unwrap();
}

mod inbox {
    include!("fixtures/inbox.rs.in");
}
#[test]
fn generated_inbox_handles_async_replies_and_native_inputs() {
    use canto_canvas::ui::Action;
    use inbox::*;
    let source = include_str!("../../../crates/language/canto-rjx/Inbox.rjx");
    assert_eq!(
        canto_canvas::compiler::compile_rjx(source).unwrap().rust,
        include_str!("fixtures/inbox.rs.in")
    );
    let mut props = Props {
        mode: Mode::Starred,
        ..Props::default()
    };
    let mut life = Lifecycle::default();
    assert!(life.mount(&mut props));
    assert!(!life.mount(&mut props));
    assert!(life.is_mounted());
    let mut resources = Resources::default();
    let stale = resources.start_messages(&mut props);
    let reply = resources.start_messages(&mut props);
    assert!(!stale.finish(Ok(vec![])));
    let busy = render(&props).unwrap();
    assert!(busy.get("busy").is_some());
    assert_eq!(busy.get("mode").unwrap().text, "Starred");
    assert_eq!(busy.get("total").unwrap().text, "9");
    assert_eq!(busy.get("gain").unwrap().value, 0.25);
    assert!(update(&mut props, &Action::Slide("gain".into(), 0.75)));
    let check = Action::Click("enabled".into());
    assert!(event(&check).is_none());
    assert!(update(&mut props, &check));
    assert!(
        std::thread::spawn(move || reply.finish(Ok(vec![Message {
            id: "42".into(),
            subject: "Ready".into()
        }])))
        .join()
        .unwrap()
    );
    assert!(resources.poll(&mut props));
    let ui = reconcile(&props, Some(&busy)).unwrap();
    assert_eq!(ui.get("gain").unwrap().value, 0.75);
    assert!(ui.get("enabled").unwrap().checked);
    assert!(ui.get("busy").is_none());
    assert!(ui.elements().iter().any(|e| e.text == "Ready"));
    assert!(
        resources
            .start_messages(&mut props)
            .finish(Err("offline".into()))
    );
    assert!(resources.poll(&mut props));
    assert_eq!(
        render(&props).unwrap().get("error").unwrap().text,
        "offline"
    );
    let reply = resources.start_messages(&mut props);
    assert!(resources.cancel_messages(&mut props));
    assert!(!reply.finish(Ok(vec![])));
    assert!(life.unmount(&mut props));
    assert!(!life.unmount(&mut props));
    assert_eq!(props.count, 0);
}
