use canto_canvas::ui::Ui;

fn bounds(ui: &Ui, index: usize) -> (f32, f32, f32, f32) {
    let b = ui.elements()[index].bounds;
    (b.x, b.y, b.w, b.h)
}

#[test]
fn subgrid_inherits_used_spans_names_and_gaps_on_both_axes() {
    let mut ui = Ui::parse(
        "<Root><Hidden/><Overlay/><Row><A/><B/></Row></Root>",
        "Root { display:grid; grid-template-columns:30px 1fr [detail] 2fr; grid-template-rows:40px 1fr; gap:6px 10px }
         Hidden { display:none } Overlay { position:absolute }
         Row { display:grid; grid-template:subgrid / subgrid; grid-column:2 / -1; grid-row:1 / -1 }
         B { grid-column:detail; grid-row:2 }",
    ).unwrap();
    for w in [350., 650., 350.] {
        ui.try_layout(w, 200.).unwrap();
        let unit = (w - 50.) / 3.;
        assert_eq!(bounds(&ui, 4), (40., 0., unit, 40.));
        assert_eq!(bounds(&ui, 5), (50. + unit, 46., 2. * unit, 154.));
    }
}

#[test]
fn subgrid_reconciles_padding_local_gap_and_nested_spans() {
    let mut ui = Ui::parse(
        "<Root><Row><Nested><A/><B/></Nested><C/></Row></Root>",
        "Root {display:grid;grid-template-columns:repeat(3,1fr);column-gap:10px}
         Row, Nested {display:grid; grid-template-columns:subgrid}
         Row {grid-column:1/-1;padding-inline:4px;column-gap:0}
         Nested {grid-column:span 2}",
    )
    .unwrap();
    ui.try_layout(320., 100.).unwrap();
    assert_eq!(bounds(&ui, 3), (4., 0., 101., 100.));
    assert_eq!(bounds(&ui, 4), (105., 0., 110., 100.));
    assert_eq!(bounds(&ui, 5), (215., 0., 101., 100.));
}

#[test]
fn subgrid_tracks_follow_direction_and_reset_at_breakpoints() {
    let mut ui = Ui::parse(
        "<Root><Row><A/><B/></Row></Root>",
        "Root {display:grid;direction:rtl;grid-template-columns:50px 1fr;gap:10px}
         Row {display:grid;grid-column:1/-1;grid-template-columns:subgrid}
         @media (min-width:400px) {Row {grid-template-columns:1fr 1fr}}",
    )
    .unwrap();
    for (w, a, b) in [
        (300., (250., 50.), (0., 240.)),
        (400., (200., 200.), (0., 200.)),
        (300., (250., 50.), (0., 240.)),
    ] {
        ui.try_layout(w, 100.).unwrap();
        assert_eq!(bounds(&ui, 2), (a.0, 0., a.1, 100.));
        assert_eq!(bounds(&ui, 3), (b.0, 0., b.1, 100.));
    }
}

#[test]
fn columns_balance_boxes_at_used_width_and_preserve_auto_height() {
    let mut ui = Ui::parse(
        "<Root><List><A/><B/><C/><D/></List><Tail/></Root>",
        "List {display:block;columns:100px 2;column-gap:10px}
         List > * {height:20px} B {height:30px} Tail {height:5px}",
    )
    .unwrap();
    for w in [230., 180., 230.] {
        ui.try_layout(w, 300.).unwrap();
        let wide = w > 200.;
        let width = if wide { 110. } else { 180. };
        assert_eq!(bounds(&ui, 2), (0., 0., width, 20.));
        assert_eq!(
            bounds(&ui, 4),
            if wide {
                (120., 0., 110., 20.)
            } else {
                (0., 50., 180., 20.)
            }
        );
        assert_eq!(bounds(&ui, 6).1, if wide { 50. } else { 90. });
    }
}

#[test]
fn columns_span_avoid_force_and_restyle() {
    let mut ui = Ui::parse(
        "<Root><A/><B id='b'/><C/><Head/><D/><E/></Root>",
        "Root {display:block;columns:2;column-gap:0}
         Root > * {height:20px} B {break-after:avoid-column}
         Head {column-span:all;height:10px} E {break-before:column}",
    )
    .unwrap();
    ui.try_layout(200., 200.).unwrap();
    assert_eq!(bounds(&ui, 2), (100., 0., 100., 20.));
    assert_eq!(bounds(&ui, 3), (100., 20., 100., 20.));
    assert_eq!(bounds(&ui, 4), (0., 40., 200., 10.));
    assert_eq!(bounds(&ui, 6), (100., 50., 100., 20.));
    ui.set_inline_style("b", "break-after:column").unwrap();
    ui.try_layout(200., 200.).unwrap();
    assert_eq!(bounds(&ui, 2), (0., 20., 100., 20.));
    assert_eq!(bounds(&ui, 3), (100., 0., 100., 20.));
}

#[test]
fn columns_sequential_rtl_and_invalid_syntax() {
    let mut ui = Ui::parse(
        "<Root><A/><B/><C/><D/></Root>",
        "Root {display:block;columns:2 auto;column-fill:auto;font-size:20px;direction:rtl}
         Root > * {height:20px}",
    )
    .unwrap();
    ui.try_layout(200., 60.).unwrap();
    assert_eq!(bounds(&ui, 3), (110., 40., 90., 20.));
    assert_eq!(bounds(&ui, 4), (0., 0., 90., 20.));
    for declaration in [
        "columns:0",
        "columns:2 3",
        "columns:20px 12px",
        "column-width:0px",
        "column-count:1.5",
        "column-fill:no",
        "column-span:2",
        "break-after:bad",
    ] {
        assert!(
            Ui::parse("<Root/>", &format!("Root{{{declaration}}}")).is_err(),
            "{declaration}"
        );
    }
}

#[test]
fn table_auto_and_fixed_share_columns_and_account_for_border_spacing() {
    let mut ui = Ui::parse(
        "<Root><Table id='t'><Row><A/><B/></Row><Row><C/><D/></Row></Table><Tail/></Root>",
        "Table {display:table; border-spacing:10px 4px}
         Row {display:table-row}
         Row > * {display:table-cell;height:20px}
         A {width:40px} C {width:70px} Tail {height:10px}",
    )
    .unwrap();
    for (mode, width) in [("auto", 70.), ("fixed", 40.), ("auto", 70.)] {
        ui.set_inline_style("t", &format!("table-layout:{mode}"))
            .unwrap();
        ui.try_layout(230., 150.).unwrap();
        assert_eq!(bounds(&ui, 3), (10., 4., width, 20.));
        assert_eq!(bounds(&ui, 4), (20. + width, 4., 200. - width, 20.));
        assert_eq!(bounds(&ui, 6), (10., 28., width, 20.));
        assert_eq!(bounds(&ui, 7), (20. + width, 28., 200. - width, 20.));
        assert_eq!(bounds(&ui, 8).1, 52.);
    }
}

#[test]
fn table_measures_intrinsic_cell_contents_across_rows() {
    let mut ui = Ui::parse(
        "<Table><Row><Cell><Small/></Cell><Cell><Small/></Cell></Row><Row><Cell><Wide/></Cell><Cell><Small/></Cell></Row></Table>",
        "Table {display:table}
         Row {display:table-row} Cell {display:table-cell}
         Small {width:30px;height:10px} Wide {width:90px;height:20px}",
    ).unwrap();
    ui.try_layout(120., 80.).unwrap();
    assert_eq!(bounds(&ui, 2), (0., 0., 90., 10.));
    assert_eq!(bounds(&ui, 4), (90., 0., 30., 10.));
    assert_eq!(bounds(&ui, 9), (90., 10., 30., 20.));
    for declaration in [
        "border-spacing:2%",
        "border-spacing:3px -1px",
        "table-layout:wrong",
    ] {
        assert!(Ui::parse("<Table/>", &format!("Table{{{declaration}}}")).is_err());
    }
}

#[test]
fn grid_inside_columns_resolves_subgrid_at_column_width() {
    let mut ui = Ui::parse(
        "<Root><Grid><Sub><A/><B/></Sub></Grid><Grid/></Root>",
        "Root {display:block;columns:2;column-gap:10px}
         Grid {display:grid;grid-template-columns:30px 1fr;height:20px}
         Sub {display:grid;grid-template-columns:subgrid;grid-column:1/-1}",
    )
    .unwrap();
    ui.try_layout(230., 100.).unwrap();
    assert_eq!(bounds(&ui, 4), (30., 0., 80., 20.));
    assert_eq!(bounds(&ui, 5), (120., 0., 110., 20.));
}

#[test]
fn text_edits_follow_live_column_changes() {
    let mut ui = Ui::parse(
        "<Root id='root'><Text id='a'>One</Text><Text>Two</Text></Root>",
        "Root{display:block;column-gap:0} .columns{columns:2} Text{height:20px}",
    )
    .unwrap();
    ui.try_layout(200., 200.).unwrap();
    for (class, x, text) in [("columns", 100., "First"), ("", 0., "Second")] {
        assert!(ui.set_class("root", class));
        ui.try_layout(200., 200.).unwrap();
        assert!(ui.set_text("a", text));
        ui.try_layout(200., 200.).unwrap();
        assert_eq!(bounds(&ui, 2).0, x);
    }
}

#[test]
fn nested_positioning_follows_scrollport_and_preserves_paint_order() {
    let mut ui=Ui::parse("<Root><Section><Header/><Body/><Pin/></Section><Rest/></Root>","Root{overflow:auto} Section{height:120px} Header{position:sticky;top:0;height:20px;z-index:2} Body{height:100px} Pin{position:fixed;top:0;left:0;width:10px;height:10px;z-index:3} Rest{height:200px}").unwrap();
    ui.try_layout(240., 100.).unwrap();
    assert!(ui.scroll(40., 40., 0., 60.));
    assert_eq!(ui.inspect_at(30., 5.), Some(2));
    assert_eq!(ui.inspect_at(5., 5.), Some(4));
    assert!(ui.scroll(40., 40., 0., 50.));
    assert_eq!(ui.inspect_at(30., 5.), Some(2));
    assert_eq!(ui.inspect_at(30., 15.), Some(5));
}

#[test]
fn explicit_subgrid_items_enlarge_parent_intrinsic_tracks() {
    let mut ui=Ui::parse("<Root><Row><A id='a'/><B/></Row><Marker/></Root>","Root{display:grid;grid-template-columns:auto 1fr}Row{display:grid;grid-template-columns:subgrid;grid-column:1/-1}A{grid-column:1;width:84px}B{grid-column:2}Marker{grid-column:2}").unwrap();
    for width in [84, 32, 110] {
        ui.set_property("a", "width", &format!("{width}px"))
            .unwrap();
        ui.try_layout(240., 100.).unwrap();
        assert_eq!(bounds(&ui, 4).0, width as f32);
        assert_eq!(bounds(&ui, 3).0, width as f32);
    }
}

#[test]
fn table_caption_spans_and_collapsed_spacing() {
    let mut ui=Ui::parse("<Root><Table><Caption/><Row><Cell rowspan='2'/><Cell colspan='2'/></Row><Row><Cell/><Cell/></Row></Table></Root>","Table{display:table;border-spacing:8px;border-collapse:collapse}Caption{display:table-caption;height:14px}Row{display:table-row}Cell{display:table-cell;height:20px}").unwrap();
    ui.try_layout(240., 100.).unwrap();
    assert_eq!(bounds(&ui, 2), (0., 0., 240., 14.));
    assert_eq!(bounds(&ui, 4), (0., 14., 80., 40.));
    assert_eq!(bounds(&ui, 5), (80., 14., 160., 20.));
    assert_eq!(bounds(&ui, 7), (80., 34., 80., 20.));
}
