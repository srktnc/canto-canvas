use canto_canvas::ui::Ui;

#[test]
fn tolerant_mode_keeps_valid_neighbors_and_reports_locations_once() {
    let css = "Item {WIDTH: 31px;\n  /*x*/future-widget: green; height: 9px}\n@media (max-width: 400px) { Item {unknown-prop: 1} }";
    let xml = "<Window><Item/><Item/></Window>";
    assert!(Ui::parse(xml, css).is_err());
    let mut ui = Ui::parse_tolerant(xml, css).unwrap();
    let warnings = ui.css_warnings();
    assert_eq!(warnings.len(), 1);
    assert_eq!((warnings[0].line, warnings[0].column), (2, 8));
    assert_eq!(warnings[0].property, "future-widget");
    ui.try_layout(200., 200.).unwrap();
    let r = ui.elements()[1].bounds;
    assert_eq!((r.w, r.h), (31., 9.));
    assert_eq!(ui.css_warnings().len(), 2);
    assert!(Ui::parse_tolerant(xml, "Item{width:").is_err());
}

#[test]
fn attribute_flags_and_custom_property_case() {
    let mut ui=Ui::parse("<Window><Item lang='en-US'/></Window>","Item{--A:14px;--a:33px} [lang|=EN i]{width:var(--A)} [lang^=EN s]{width:var(--a)} [lang*='']{width:0}").unwrap();
    ui.try_layout(100., 100.).unwrap();
    assert_eq!(ui.elements()[1].bounds.w, 14.);
}

#[test]
fn stable_local_changes_skip_unrelated_reflow() {
    let mut ui = Ui::parse(
        "<Window><Box id='a'/><Box id='b'/><Box id='c'/></Window>",
        "Box{height:14px} .paint{background:red} .larger{height:24px} .last{order:3}",
    )
    .unwrap();
    ui.try_layout(200., 200.).unwrap();
    ui.set_class("a", "paint");
    ui.try_layout(200., 200.).unwrap();
    assert_eq!(ui.layout_stats().layout_passes, 0);
    assert_eq!(ui.layout_stats().styles_resolved, 1);
    ui.set_class("a", "larger");
    ui.try_layout(200., 200.).unwrap();
    assert_eq!(ui.layout_stats().layout_passes, 1);
    assert_eq!(ui.get("b").unwrap().bounds.y, 24.);
    ui.set_class("a", "last");
    ui.try_layout(200., 200.).unwrap();
    assert_eq!(ui.get("a").unwrap().bounds.y, 28.);
    assert_eq!(ui.get("b").unwrap().bounds.y, 0.);
}

#[test]
fn mutation_rechecks_empty_and_keeps_neighboring_declarations() {
    let mut ui = Ui::parse(
        "<Window><Text id='msg' class='base' style='height:20px'/></Window>",
        ".base{width:44px}.base:empty{width:55px}.base.on{width:77px}",
    )
    .unwrap();
    ui.try_layout(200., 100.).unwrap();
    assert_eq!(ui.get("msg").unwrap().bounds.w, 55.);
    ui.set_text("msg", "ok");
    ui.try_layout(200., 100.).unwrap();
    assert_eq!(ui.get("msg").unwrap().bounds.w, 44.);
    assert!(ui.toggle_class("msg", "on", true));
    ui.try_layout(200., 100.).unwrap();
    assert_eq!(ui.get("msg").unwrap().bounds.w, 77.);
    assert!(!ui.toggle_class("msg", "two tokens", true));
    assert!(ui.toggle_class("msg", "on", false));
    ui.set_property("msg", "width", "80px").unwrap();
    assert!(ui.set_property("msg", "width", "90px;height:90px").is_err());
    ui.try_layout(200., 100.).unwrap();
    let r = ui.get("msg").unwrap().bounds;
    assert_eq!([r.w, r.h], [80., 20.]);
}

#[test]
fn distant_edits_preserve_inheritance_and_retry_atomically() {
    let xml = "<Window><A id='a'><Box id='child'/></A><Gap/><B id='b'><Box id='end'/></B></Window>";
    let mut ui = Ui::parse(xml, "Box{width:var(--w,10px);height:4px}.wide{--w:30px}").unwrap();
    ui.try_layout(200., 200.).unwrap();
    ui.set_class("b", "wide");
    ui.set_variable("a", "--w", "20px").unwrap();
    ui.set_property("child", "background", "red").unwrap();
    ui.set_property("end", "width", "invalid").unwrap();
    assert!(ui.try_layout(200., 200.).is_err());
    assert_eq!(ui.get("child").unwrap().bounds.w, 10.);
    ui.set_inline_style("end", "").unwrap();
    ui.try_layout(200., 200.).unwrap();
    assert_eq!(ui.layout_stats().styles_resolved, 4);
    assert_eq!(ui.get("child").unwrap().bounds.w, 20.);
    assert_eq!(ui.get("end").unwrap().bounds.w, 30.);
}
