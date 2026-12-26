//! Bounded regression workloads. These exercise state churn without a GPU.
use canto_canvas::{
    paint::Rect,
    ui::{Pointer, Ui},
    widgets::{Dock, DockLayout, Placement},
};

#[test]
fn repeated_edits_and_pointer_capture_stay_consistent() {
    let mut ui = Ui::parse(
        "<Window><Button id='go'>Run</Button><Text id='n'>0</Text></Window>",
        "Button{height:40px}Text{height:30px}",
    )
    .unwrap();
    for i in 0..2000 {
        let label = format!("Row {i} 🦀");
        assert!(ui.set_text("n", &label));
        ui.try_layout(400. + (i % 3) as f32, 200.).unwrap();
        ui.pointer(5., 5., Pointer::Down);
        if i % 2 == 0 {
            ui.cancel();
        }
        assert_eq!(ui.pointer(5., 5., Pointer::Up).is_some(), i % 2 != 0);
        assert_eq!(ui.elements().len(), 3);
        assert_eq!(ui.get("n").unwrap().text, label);
    }
}
#[test]
fn randomized_docking_round_trips() {
    let mut layout = DockLayout::new(10);
    let mut state = 789_u32;
    for _ in 0..1500 {
        state = state.wrapping_mul(1664525).wrapping_add(1013904223);
        let a = (state % 10) as usize;
        let b = ((state >> 8) % 10) as usize;
        match state >> 30 {
            0 => layout.float(a, Rect::new(0., 0., 320., 240.)),
            1 => layout.place(a, b, Placement::Split(Dock::Left, 0.32)),
            2 => layout.place(a, b, Placement::Before),
            _ => layout.place(a, b, Placement::After),
        };
        let json = layout.to_json();
        let restored = DockLayout::from_json(&json, 10).unwrap();
        assert_eq!(restored.to_json(), json);
    }
}
#[test]
fn bounded_css_mutations_never_panic() {
    let css = "Window{display:grid;grid-template-columns:1fr 2fr}Text{width:calc(50% + 2px);color:#00ff00;transform:translateX(2px)}";
    for i in 0..css.len() {
        for replacement in ["", "}", "(", "İ", "NaN", "/*"] {
            let mut mutated = css.to_owned();
            mutated.replace_range(i..=i, replacement);
            if let Ok(mut view) = Ui::parse("<Window><Text>Test</Text></Window>", &mutated) {
                let _ = view.try_layout(200., 100.);
            }
        }
    }
}
