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
