//! Local, packaged examples shared by the CLI and MCP.
use serde_json::{Value, json};
pub const NAMES: &[&str] = &["mixer", "queue", "settings", "library"];
pub fn recipe(name: &str) -> Option<Value> {
    macro_rules! load{
    ($name:literal)=>{{
        macro_rules! source{($file:literal)=>{include_str!(concat!("../../recipes/",$name,"/",$file))}}
        json!({"ui":source!("view.ui"),"css":source!("view.css"),"props":serde_json::from_str::<Value>(source!("view.props.json")).unwrap(),"steps":serde_json::from_str::<Value>(source!("steps.json")).unwrap()})
    }}
 }
    Some(match name {
        "mixer" => load!("mixer"),
        "queue" => load!("queue"),
        "settings" => load!("settings"),
        "library" => load!("library"),
        _ => return None,
    })
}
#[test]
fn recipes_replay_at_both_breakpoints() {
    for name in NAMES {
        let case = recipe(name).unwrap();
        let program =
            super::Program::parse(case["ui"].as_str().unwrap(), case["css"].as_str().unwrap())
                .unwrap();
        for width in [360., 900.] {
            let mut props = case["props"].clone();
            let mut ui = program.render(&props, None).unwrap();
            ui.try_layout(width, 540.).unwrap();
            let result = ui
                .drive(&case["steps"], Some((&program, &mut props)))
                .unwrap_or_else(|e| panic!("{name} at {width}: {e}"));
            if *name == "queue" {
                assert_eq!(result["actions"][0]["event"], "Open")
            }
        }
    }
}
