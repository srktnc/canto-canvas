//! Regression coverage for the CSS engine's third development cycle.
use canto_canvas::ui::Ui;
fn sample(css: &str) -> Ui {
    let mut ui = Ui::parse("<Root id='root'><A/><B id='b'/></Root>", css).unwrap();
    ui.try_layout(240., 120.).unwrap();
    ui
}

#[test]
fn custom_property_aliases_use_declaring_scope() {
    let mut ui = sample(
        "Root{--alias:calc(var(--n) + 2px);--n:10px;--invalid:var(--unknown)} B{--n:40px;--unknown:20px;width:var(--alias);height:var(--invalid, 9px)}",
    );
    let b = ui.get("b").unwrap().bounds;
    assert_eq!((b.w, b.h), (12., 9.));
    ui.set_variable("root", "--n", "25px").unwrap();
    ui.try_layout(240., 120.).unwrap();
    assert_eq!(ui.get("b").unwrap().bounds.w, 27.);
}
