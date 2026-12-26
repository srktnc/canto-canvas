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
