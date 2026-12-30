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

/// Exercise longer runs explicitly. Each seed is reproducible and failures
/// identify the operation that should be reduced to a regression case.
#[test]
#[ignore = "long CSS and layout mutation run"]
fn seeded_css_and_retained_layout_soak() {
    let xml = "<Root><Row><Box id='a'/><Box id='b'/></Row></Root>";
    let tokens = [
        ".hot",
        ":is(Box)",
        ":has(> Box)",
        ":nth-child(2n)",
        ":not(.cold)",
        ":focus-visible",
        "[id]",
        "Row > Box",
    ];
    let values = [
        "auto",
        "3px",
        "calc(30% - 2px)",
        "min(2em,25%)",
        "var(--dim,1px)",
        "١",
        "NaN",
        "0",
        "(",
        "/*",
        "1fr",
        "50%",
    ];
    let mut seed = 0xf132_8ad1_u32;
    let mut next = |n: usize| {
        seed = seed.wrapping_mul(1664525).wrapping_add(1013904223);
        ((seed >> 8) as usize) % n
    };
    let mut parsed = 0;
    for _ in 0..20000 {
        let prop = ["height", "width", "padding", "margin-left"][next(4)];
        let css = format!(
            "Row{{height:60px;flex-direction:row}} Box{{height:10px;width:15px}} {}{{{prop}:{}}}",
            tokens[next(tokens.len())],
            values[next(values.len())]
        );
        let Ok(mut ui) = Ui::parse(xml, &css) else {
            continue;
        };
        let w = (80 + next(1024)) as f32;
        if ui.try_layout(w, 160.).is_err() {
            continue;
        }
        parsed += 1;
        assert!(ui.set_class("a", "hot"));
        let fresh =
            Ui::parse(&xml.replace("id='a'", "id='a' class='hot'"), &css).and_then(|mut view| {
                view.try_layout(w, 160.)?;
                Ok(view)
            });
        let left = ui.try_layout(w, 160.);
        assert_eq!(left.is_ok(), fresh.is_ok(), "{css}");
        if let Ok(fresh) = fresh {
            for id in ["a", "b"] {
                let a = ui.get(id).unwrap().bounds;
                let b = fresh.get(id).unwrap().bounds;
                assert_eq!([a.x, a.y, a.w, a.h], [b.x, b.y, b.w, b.h], "{css}");
            }
        }
    }
    assert!(parsed > 4000);
    println!("{parsed} layouts accepted from 20000 seeds");
}

#[test]
fn large_document_random_edits_match_contiguous_text_and_history() {
    use canto_canvas::editor::Document;
    let mut reference = "start π\n".repeat(20000);
    let mut document = Document::new(&reference, true);
    let mut state = 42usize;
    for i in 0..10000 {
        state = state.wrapping_mul(1664525).wrapping_add(1013904223);
        let at = reference.floor_char_boundary(state % reference.len());
        let insertion = ["x", "\n", "β", "\n🌱\n", " "][i % 5];
        document.move_to(at, false);
        document.insert(insertion);
        if i % 11 == 0 {
            document.undo();
            assert_eq!(document.len_bytes(), reference.len());
            document.redo();
        }
        reference.insert_str(at, insertion);
        if i % 250 == 0 {
            assert_eq!(document.text(), reference);
            assert_eq!(document.line_count(), reference.matches('\n').count() + 1);
        }
    }
    assert_eq!(document.text(), reference);
}
