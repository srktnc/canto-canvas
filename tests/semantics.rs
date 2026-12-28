use canto_canvas::{
    compiler::{Program, compile, row_id},
    prelude::*,
};
use winit::keyboard::{Key, ModifiersState, NamedKey};
mod generated {
    include!("semantics/view.rs.in");
}
#[test]
fn compiled_and_runtime_semantics_match_after_row_expansion() -> Result<(), String> {
    let source = include_str!("semantics/view.ui");
    let css = include_str!("semantics/style.css");
    assert_eq!(
        compile(source, css)?.rust,
        include_str!("semantics/view.rs.in")
    );
    let data = serde_json::json!({"rows":["A","B"]});
    assert!(generated::event(&Action::Click("late".into())).is_none());
    let program = Program::parse(source, css)?;
    for mut ui in [
        generated::render(&generated::Props {
            rows: vec!["A".into(), "B".into()],
        })?,
        program.render(&data, None)?,
    ] {
        ui.try_layout(320., 320.)?;
        let mut ev = Events::default();
        let row = row_id("item", &["A"]);
        for expected in ["first", "late", &row] {
            ev.key(
                &mut ui,
                Key::Named(NamedKey::Tab),
                ModifiersState::empty(),
                true,
            );
            assert_eq!(ui.focused_id(), Some(expected));
        }
        ev.key(
            &mut ui,
            Key::Named(NamedKey::Tab),
            ModifiersState::SHIFT,
            true,
        );
        assert_eq!(ui.focused_id(), Some("late"));
        assert!(ev.focus(&mut ui, "skip"));
        assert_eq!(ui.attribute(3, "draggable"), Some("true"));
        assert_eq!(ui.attribute(6, "dropzone"), Some("true"));
        assert_eq!(ui.attribute(8, "aria-label"), Some("Destination"));
        #[cfg(feature = "desktop")]
        {
            use accesskit::{NodeId, Role};
            let tree = ui.accessibility_tree(1.);
            let button = &tree.nodes[3].1;
            assert_eq!(button.role(), Role::Switch);
            assert_eq!(button.labelled_by(), &[NodeId(2)]);
            assert_eq!(button.described_by(), &[NodeId(3)]);
            assert_eq!(button.is_expanded(), Some(false));
            assert_eq!(tree.nodes[8].1.role(), Role::Tab);
        }
    }
    Ok(())
}
