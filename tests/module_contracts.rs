//! Compile the concrete signatures used by application hosts.
use canto_canvas::{
    compiler::{self, Generated},
    editor::Document,
    paint::graph::{GraphStats, RenderGraph},
    ui::Ui,
    widgets::{DockLayout, Placement, data::Cell},
};
use std::{collections::BTreeMap, time::Duration};
#[test]
fn public_adapter_signatures() {
    let _: fn(&str, &str) -> Result<Ui, String> = Ui::parse;
    let _: fn(&str) -> Result<Generated, String> = compiler::compile_rjx;
    let _: fn(&str, &str) -> Result<Generated, String> = compiler::compile_rjx_styled;
    let _: fn(&str, &BTreeMap<String, String>) -> Result<Generated, String> =
        compiler::compile_rjx_components;
    let _: fn(&mut RenderGraph, &[usize], f32, Duration) -> Result<GraphStats, String> =
        RenderGraph::render_many;
    let _: fn(&mut Document, &str) -> bool = Document::toggle_line_comment;
    let _: fn(&Document, usize) -> &str = Document::line;
    let _: fn(&mut DockLayout, usize, usize, Placement) -> bool = DockLayout::place;
    assert_eq!(Cell { row: 12, column: 0 }.row, 12);
}

#[cfg(feature = "shadcn")]
#[test]
fn native_theme_and_application_styles_are_public() {
    use canto_canvas::shadcn::{Control, DARK, Tokens};
    let _: fn(&Tokens, &str) -> String = Tokens::application;
    let markup = Control::Primary.view("approve", "Approve & close");
    let mut ui = Ui::parse(
        &format!("<Window>{markup}</Window>"),
        &DARK.application("Button{height:40px}"),
    )
    .unwrap();
    ui.try_layout(220., 140.).unwrap();
    let button = ui.get("approve").unwrap();
    assert_eq!(button.text, "Approve & close");
    assert_eq!(button.bounds.h, 40.);
    let _ = canto_canvas::design::themed_widgets(DARK);
}
