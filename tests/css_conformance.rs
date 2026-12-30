//! Hand-authored expected geometry for Canto's documented CSS subset.
//! These cases exercise computed outcomes as opposed to syntax acceptance.
use canto_canvas::ui::Ui;

#[test]
fn selector_and_cascade_outcomes() {
    let xml = "<Root><Box/><Item id='target' class='token' lang='en-GB'/><Item/></Root>";
    for (selector, width) in [
        ("Root > Box + Item", 17.),
        ("Box ~ Item:last-child", 9.),
        ("Item:nth-child(2n)", 17.),
        ("Item:nth-child(-n + 1)", 9.),
        ("Item:nth-last-child(2)", 17.),
        ("Item:first-of-type", 17.),
        ("Item:only-of-type", 9.),
        ("Item:nth-last-of-type(2)", 17.),
        ("Root:has(> Box + Item.token) > #target", 17.),
        ("Item:has(+ Item:last-child)", 17.),
        ("Item:not(.token, #none)", 9.),
        ("Item:is(.token, #none)", 17.),
        ("[lang|=en]", 17.),
        ("[lang$=GB]", 17.),
        ("[lang~=en]", 9.),
        ("[lang^=EN i]", 17.),
        ("[lang*=EN s]", 9.),
        ("[class~=token]:empty", 17.),
    ] {
        let mut ui = Ui::parse(xml, &format!("*{{width:9px}}{selector}{{width:17px}}")).unwrap();
        ui.try_layout(240., 120.).unwrap();
        assert_eq!(ui.get("target").unwrap().bounds.w, width, "{selector}");
    }

    for (css, width) in [
        ("#target{width:11px}.token{width:13px}", 11.),
        ("#target{width:11px}.token{width:13px!important}", 13.),
        ("Item{width:11px}:where(#target){width:13px}", 11.),
        (
            "#target{width:11px}Item:is(.token,#absent){width:13px}",
            13.,
        ),
        (
            "@layer a,b;@layer b{Item{width:11px}}@layer a{#target{width:13px}}",
            11.,
        ),
        (
            "@layer a,b;@layer b{Item{width:11px!important}}@layer a{Item{width:13px!important}}",
            13.,
        ),
        (
            "@layer a{Item{width:11px}}@layer b{Item{width:13px;width:revert-layer}}",
            11.,
        ),
        ("Root{--n:11px; & > .token{width:var(--n,13px)}}", 11.),
        ("Item{width:var(--absent,var(--also-absent,13px))}", 13.),
    ] {
        let mut ui = Ui::parse(xml, css).unwrap();
        ui.try_layout(240., 120.).unwrap();
        assert_eq!(ui.get("target").unwrap().bounds.w, width, "{css}");
    }
}

#[test]
fn box_geometry_and_track_sizing() {
    for (css, expected) in [
        (
            "Root{padding:4px 10px} B{width:50%;height:12px}",
            [10., 4., 110., 12.],
        ),
        (
            "Root{flex-direction:row;gap:6px} A{width:40px} B{flex-grow:1}",
            [46., 0., 194., 120.],
        ),
        (
            "Root{display:grid;grid-template-columns:1fr 3fr;gap:8px}",
            [66., 0., 174., 120.],
        ),
        (
            "B{box-sizing:content-box;width:36px;height:8px;padding:2px 4px}",
            [0., 0., 44., 12.],
        ),
        (
            "B{width:70%;max-width:100px;min-height:24px}",
            [0., 0., 100., 24.],
        ),
        (
            "Root{position:relative} B{position:absolute;right:6px;bottom:7px;width:10px;height:20px}",
            [224., 93., 10., 20.],
        ),
        (
            "Root{font-size:12px} B{font-size:150%;width:2em;height:2rem}",
            [0., 0., 36., 24.],
        ),
        (
            "B{width:calc(50% - 10px);height:clamp(10px,20vh,60px)}",
            [0., 0., 110., 24.],
        ),
    ] {
        let mut ui = Ui::parse("<Root><A/><B id='b'/></Root>", css).unwrap();
        ui.try_layout(240., 120.).unwrap();
        let r = ui.get("b").unwrap().bounds;
        assert_eq!([r.x, r.y, r.w, r.h], expected, "{css}");
    }
}

#[test]
fn incremental_matches_fresh_layout_after_repeated_changes() {
    let xml =
        |class: &str| format!("<Root><A id='a' class='{class}'/><B id='b'><C id='c'/></B></Root>");
    for css in [
        "Root{flex-direction:row} A{width:16px} .open{width:30%} B{flex-grow:1}",
        "Root{display:grid;grid-template-columns:1fr 2fr} .open{order:5}",
        "Root:has(.open){--height:31px} B{height:var(--height,12px)}",
        ".open+B{padding:8px} .open~B C{width:calc(50% - 2px)}",
        "A{height:24px}.open{display:none} B{height:14px}",
        "@media (min-width:220px){.open+B{width:55vw}}",
    ] {
        let mut live = Ui::parse(&xml(""), css).unwrap();
        live.try_layout(240., 120.).unwrap();
        for (class, w) in [
            ("open", 240.),
            ("", 240.),
            ("open", 180.),
            ("open", 240.),
            ("", 240.),
        ] {
            live.set_class("a", class);
            live.try_layout(w, 120.).unwrap();
            let mut fresh = Ui::parse(&xml(class), css).unwrap();
            fresh.try_layout(w, 120.).unwrap();
            for (i, (a, b)) in live.elements().iter().zip(fresh.elements()).enumerate() {
                let (a, b) = (a.bounds, b.bounds);
                assert_eq!(
                    [a.x, a.y, a.w, a.h],
                    [b.x, b.y, b.w, b.h],
                    "{css} {class} {w} {i}"
                );
                assert_eq!(live.computed(i), fresh.computed(i), "{css} {class} {w} {i}");
            }
        }
    }
}

#[test]
fn filtered_sibling_positions_track_membership_and_specificity() {
    let xml = "<Root><A id='a' class='on'/><B/><A id='b' class='on'/><A id='c'/></Root>";
    let css = "A{width:1px;height:2px} A:nth-child(2 of .on, #c){width:30px} #b{width:9px} A:nth-last-child(odd of .on){height:10px}";
    let mut ui = Ui::parse(xml, css).unwrap();
    ui.try_layout(200., 200.).unwrap();
    assert_eq!(ui.get("b").unwrap().bounds.w, 30.);
    assert_eq!(ui.get("b").unwrap().bounds.h, 10.);
    assert_eq!(ui.get("c").unwrap().bounds.h, 2.);
    ui.set_class("a", "");
    ui.try_layout(200., 200.).unwrap();
    assert_eq!(ui.get("b").unwrap().bounds.w, 9.);
    assert_eq!(ui.get("c").unwrap().bounds.w, 30.);
    for bad in [
        "nth-child(2 of )",
        "nth-of-type(2 of A)",
        "nth-child(2 of A,)",
    ] {
        assert!(Ui::parse(xml, &format!("A:{bad}{{width:10px}}")).is_err());
    }
}

#[test]
fn chromium_geometry() {
    let cases: Vec<(String, [f32; 4])> =
        serde_json::from_str(include_str!("../comparisons/css/geometry.json")).unwrap();
    assert_eq!(cases.len(), 10);
    for (css, expected) in cases {
        let mut ui = Ui::parse("<Root><A/><B id='b'/></Root>", &css).unwrap();
        ui.try_layout(240., 120.).unwrap();
        let r = ui.get("b").unwrap().bounds;
        assert_eq!([r.x, r.y, r.w, r.h], expected, "{css}");
    }
}

#[test]
fn shorthand_edges_inherit_and_revert_independently() {
    for (css, expected) in [
        (
            "Root{padding:1px 2px 3px 4px}B{padding-left:inherit}",
            [8., 1.],
        ),
        (
            "Root{padding:1px;padding-left:6px}B{padding:inherit}",
            [12., 2.],
        ),
        (
            "@layer base{B{padding:4px}}@layer extra{B{padding-left:9px;padding:revert-layer}}",
            [4., 4.],
        ),
        (
            "@layer base{B{padding:4px}}@layer extra{B{padding-left:9px;all:revert-layer}}",
            [4., 4.],
        ),
    ] {
        let mut ui = Ui::parse("<Root><B><C id='c'/></B></Root>", css).unwrap();
        ui.try_layout(200., 100.).unwrap();
        let r = ui.get("c").unwrap().bounds;
        assert_eq!([r.x, r.y], expected, "{css}");
    }
}
