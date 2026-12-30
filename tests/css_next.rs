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

#[test]
fn custom_property_style_query_follows_parent_edits() {
    let mut ui=Ui::parse("<Root><Card id='a'><B/></Card></Root>","B{width:8px;height:12px} @container style(--density: compact){B{width:52px}} @container style(--density){B{height:16px}}").unwrap();
    for (value, width, height) in [("compact", 52., 16.), ("loose", 8., 16.), ("", 8., 12.)] {
        if value.is_empty() {
            ui.remove_variable("a", "--density");
        } else {
            ui.set_variable("a", "--density", value).unwrap();
        }
        ui.try_layout(240., 120.).unwrap();
        let b = ui.elements()[2].bounds;
        assert_eq!((b.w, b.h), (width, height));
    }
}

#[test]
fn anchors_inside_logical_selectors() {
    let mut ui = Ui::parse(
        "<Root><Card class='hot'/><Card/></Root>",
        "Card { width:10px; :is(&.hot) { width:70px } :where(&:not(.hot)) { height:33px } }",
    )
    .unwrap();
    ui.try_layout(300., 200.).unwrap();
    assert_eq!(ui.elements()[1].bounds.w, 70.);
    assert_eq!(ui.elements()[2].bounds.h, 33.);
    assert!(Ui::parse("<Root/>", ":where(&){width:5px}").is_err());
}

#[test]
fn layer_rollback_clears_related_shorthand_slots() {
    let mut ui=Ui::parse("<Root><A/><B/></Root>","@layer base,override; @layer base{Root{flex-direction:row;gap:4px}A{width:20px}B{flex:1}} @layer override{ Root{grid-column-gap:45px;gap:revert-layer}B{flex-grow:0;flex-basis:50px;flex:revert-layer}}").unwrap();
    ui.try_layout(240., 120.).unwrap();
    let b = ui.elements()[2].bounds;
    assert_eq!((b.x, b.w), (24., 216.));
}

#[test]
fn independent_mask_boxes_and_clipping() {
    for op in ["intersect", "subtract"] {
        let css = format!(
            "B{{mask-image:url(a),url(b);mask-composite:{op};mask-origin:padding-box,border-box;mask-clip:no-clip,padding-box;filter:brightness(110%) blur(2px)}}"
        );
        let mut ui = Ui::parse("<Root><B/></Root>", &css).unwrap();
        ui.try_layout(100., 100.).unwrap();
    }
    assert!(Ui::parse("<Root><B/></Root>", "B{mask-clip:no-clip,unknown-box}").is_err());
}

#[test]
fn planar_matrix3d_matches_affine_picking() {
    for transform in [
        "matrix3d(1,0,0,0,0,1,0,0,0,0,1,0,50,0,0,1)",
        "translateX(50px) rotate3d(0,0,-2,90deg) scale3d(1,1,1)",
    ] {
        let mut ui = Ui::parse(
            "<Root><B/></Root>",
            &format!("B{{width:20px;height:20px;transform:{transform}}}"),
        )
        .unwrap();
        ui.try_layout(120., 60.).unwrap();
        assert_eq!(ui.inspect_at(60., 10.), Some(1));
        assert_eq!(ui.inspect_at(10., 10.), Some(0));
    }
    let mut ui = Ui::parse(
        "<Root><B/></Root>",
        "Root{perspective:500px}B{width:20px;height:20px;transform:rotate3d(0,-3,0,60deg)}",
    )
    .unwrap();
    ui.try_layout(120., 60.).unwrap();
    assert_eq!(ui.inspect_at(1., 10.), Some(0));
    assert_eq!(ui.inspect_at(10., 10.), Some(1));
}

#[test]
fn blended_backgrounds_accept_distinct_repeatable_geometry() {
    let css = "B{background-image:linear-gradient(red,blue),url(pic),linear-gradient(white,black);background-clip:border-box,padding-box;background-origin:padding-box,border-box;background-blend-mode:screen,multiply;isolation:isolate}";
    let mut ui = Ui::parse("<Root><B/></Root>", css).unwrap();
    ui.try_layout(200., 100.).unwrap();
    assert!(
        Ui::parse(
            "<Root><B/></Root>",
            "B{background-origin:padding-box,invalid}"
        )
        .is_err()
    );
}

#[test]
fn self_and_root_scroll_sources_drive_live_geometry() {
    for source in ["self y", "block root"] {
        let css = format!(
            "Root{{overflow:auto;animation:slide 1s linear forwards;animation-timeline:scroll({source})}} B{{height:200px}} @keyframes slide{{from{{transform:translateX(0px)}}to{{transform:translateX(40px)}}}}"
        );
        let mut ui = Ui::parse("<Root><B/></Root>", &css).unwrap();
        ui.try_layout(200., 100.).unwrap();
        assert!(ui.scroll(50., 50., 0., 50.));
        ui.advance_animations(std::time::Duration::ZERO);
        assert_eq!(ui.inspect_at(10., 30.), None);
        assert_eq!(ui.inspect_at(25., 30.), Some(1));
    }
}
