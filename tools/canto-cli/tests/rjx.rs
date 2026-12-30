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
