//! Public parse, cascade and geometry checks for the modular CSS engine.
use canto_canvas::ui::Ui;

#[test]
fn logical_viewport_units_follow_resizes() {
    let mut ui = Ui::parse(
        "<Root><B id='b'/></Root>",
        "B{width:calc(10dvi + 20lvmin);height:25svb}",
    )
    .unwrap();
    for (w, h, x, y) in [(300., 200., 70., 50.), (200., 400., 60., 100.)] {
        ui.try_layout(w, h).unwrap();
        let b = ui.get("b").unwrap().bounds;
        assert_eq!((b.w, b.h), (x, y));
    }
    ui.set_inline_style("b", "width:50vi;height:10vb").unwrap();
    ui.try_layout(320., 130.).unwrap();
    ui.try_layout(380., 280.).unwrap();
    assert_eq!(ui.get("b").unwrap().bounds.w, 190.);
}

#[test]
fn implicit_grid_shorthand_places_along_each_axis() {
    for (value, expected) in [
        ("auto-flow 18px / 30px", (0., 18., 30., 18.)),
        ("20px / dense auto-flow 42px", (42., 0., 42., 20.)),
    ] {
        let mut ui = Ui::parse(
            "<Root><A/><B/></Root>",
            &format!("Root{{display:grid;grid:{value}}}"),
        )
        .unwrap();
        ui.try_layout(240., 120.).unwrap();
        let b = ui.elements()[2].bounds;
        assert_eq!((b.x, b.y, b.w, b.h), expected);
    }
    assert!(Ui::parse("<Root/>", "Root{display:grid;grid:auto-flow / auto-flow}").is_err());
}
