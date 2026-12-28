//! Compile the checked-in output and verify it stays in sync with its XML.
use canto_canvas::{
    compiler::{compile, row_id, row_keys},
    prelude::*,
};
use std::{cell::RefCell, rc::Rc};

mod list {
    include!("keyed/list.rs.in");
}

#[test]
fn generated_list_reconciles_at_sync() -> Result<(), String> {
    assert_eq!(
        compile(include_str!("keyed/list.ui"), "")?.rust,
        include_str!("keyed/list.rs.in")
    );
    let row = "Ç:💡<A>";
    let id = row_id("pick", &[row]);
    let other = row_id("pick", &["B"]);
    let props = signal(list::Props {
        amount: 0.4,
        visible: true,
        rows: vec![row.into(), "B".into()],
    });
    assert_eq!(list::render(&props.get())?.get(&id).unwrap().text, row);
    assert_eq!(
        list::event(&Action::Click(id.clone())),
        Some(list::Event::Pick)
    );
    assert_eq!(row_keys(&id, "pick"), Some(vec![row]));
    let read = props.clone();
    let log = Rc::new(RefCell::new(vec![]));
    let seen = log.clone();
    let mut view = App::reactive(move || read.get(), list::reconcile)
        .on(id.clone(), EventPhase::Bubble, move |e, _| match e.kind {
            EventKind::Mount => seen.borrow_mut().push("mount"),
            EventKind::Unmount => seen.borrow_mut().push("unmount"),
            EventKind::Blur => seen.borrow_mut().push("blur"),
            _ => (),
        })
        .setup(|view| view.bind_text("group", || "Members"))
        .build()?;
    let clean = log.clone();
    view.node_scope(&id)
        .unwrap()
        .on_cleanup(move || clean.borrow_mut().push("cleanup"));
    assert!(view.events.focus(&mut view.ui, &id));
    view.ui.set_checked(&id, true);
    props.update(|p| p.rows.reverse());
    props.update(|p| assert!(list::update(p, &Action::Slide("size".into(), 0.8))));
    assert!(view.try_sync()?);
    assert!(!view.try_sync()?);
    assert_eq!(view.ui.elements()[3].id, other);
    assert_eq!(view.ui.focused_id(), Some(id.as_str()));
    assert!(view.ui.get(&id).unwrap().checked);
    assert_eq!(view.ui.get("size").unwrap().value, 0.8);
    assert_eq!(*log.borrow(), ["mount"]);
    for invalid in [row, " "] {
        props.update(|p| p.rows = vec![row.into(), invalid.into()]);
        assert!(view.try_sync().is_err());
        assert!(view.ui.get(&id).unwrap().checked);
        assert_eq!(view.ui.focused_id(), Some(id.as_str()));
        assert_eq!(*log.borrow(), ["mount"]);
    }
    props.update(|p| p.visible = false);
    assert!(view.try_sync()?);
    assert!(view.ui.get("group").is_none());
    assert!(view.node_scope(&id).is_none());
    assert_eq!(*log.borrow(), ["mount", "blur", "unmount", "cleanup"]);
    props.update(|p| {
        p.visible = true;
        p.rows.clear();
    });
    assert!(view.try_sync()?);
    assert_eq!(view.ui.elements().len(), 3);
    assert_eq!(view.ui.get("group").unwrap().text, "Members");
    props.update(|p| p.rows.push(row.into()));
    assert!(view.try_sync()?);
    assert!(!view.ui.get(&id).unwrap().checked);
    drop(view);
    assert_eq!(
        *log.borrow(),
        ["mount", "blur", "unmount", "cleanup", "mount", "unmount"]
    );
    Ok(())
}

#[test]
fn nested_keys_use_unambiguous_paths() {
    let target = row_id("item", &["a", "b:💡"]);
    assert_ne!(target, row_id("item", &["ab:", "💡"]));
    assert_eq!(row_keys(&target, "item"), Some(vec!["a", "b:💡"]));
    assert_eq!(row_keys(&target, "other"), None);
    assert_eq!(row_keys("@4:item1:💡", "item"), None);
    let xml = include_str!("keyed/list.ui");
    for bad in ["key=\"other\"", "", "bind-checked=\"visible\" key=\"row\""] {
        assert!(compile(&xml.replace("key=\"row\"", bad), "").is_err());
    }
}

#[test]
fn pointer_capture_tracks_a_moved_row_and_cancels_on_removal() -> Result<(), String> {
    let props = signal(list::Props {
        amount: 0.5,
        visible: true,
        rows: vec!["A".into(), "B".into()],
    });
    let read = props.clone();
    let id = row_id("pick", &["A"]);
    let cancels = Rc::new(RefCell::new(0));
    let seen = cancels.clone();
    let mut view = App::reactive(move || read.get(), list::reconcile)
        .on(id.clone(), EventPhase::Bubble, move |e, _| {
            if e.kind == EventKind::PointerCancel {
                *seen.borrow_mut() += 1;
            }
        })
        .build()?;
    let (x, y) = view.ui.get(&id).unwrap().bounds.center();
    view.events.pointer(&mut view.ui, x, y, Pointer::Down);
    props.update(|p| p.rows.reverse());
    assert!(view.try_sync()?);
    let (x, y) = view.ui.get(&id).unwrap().bounds.center();
    assert_eq!(
        view.events.pointer(&mut view.ui, x, y, Pointer::Up),
        Some(Action::Click(id.clone()))
    );
    view.events.pointer(&mut view.ui, x, y, Pointer::Down);
    props.update(|p| p.rows.clear());
    assert!(view.try_sync()?);
    assert_eq!(*cancels.borrow(), 1);
    assert_eq!(view.events.pointer(&mut view.ui, x, y, Pointer::Up), None);
    Ok(())
}

#[test]
fn runtime_and_generated_rows_match_after_reorder_and_removal() -> Result<(), String> {
    use canto_canvas::compiler::Program;
    use serde_json::json;
    let program = Program::parse(include_str!("keyed/list.ui"), "")?;
    let props = |visible, rows: Vec<String>| list::Props {
        amount: 0.25,
        visible,
        rows,
    };
    let mut previous = None;
    let id = row_id("pick", &["Ç:💡<A>"]);
    for inputs in [
        props(true, vec!["B".into(), "Ç:💡<A>".into()]),
        props(true, vec!["Ç:💡<A>".into(), "B".into()]),
        props(false, vec![]),
    ] {
        let mut data = json!({"visible":inputs.visible,"amount":inputs.amount,"rows":inputs.rows});
        let mut runtime = program.render(&data, previous.as_ref())?;
        let mut generated = list::reconcile(&inputs, previous.as_ref())?;
        runtime.try_layout(300., 240.)?;
        generated.try_layout(300., 240.)?;
        assert_eq!(runtime.elements().len(), generated.elements().len());
        for (a, b) in runtime.elements().iter().zip(generated.elements()) {
            assert_eq!(
                (&a.id, &a.text, a.value, a.checked, a.bounds.y),
                (&b.id, &b.text, b.value, b.checked, b.bounds.y)
            );
        }
        let action = Action::Click(id.clone());
        assert_eq!(
            program
                .dispatch(&runtime, &mut data, &action)?
                .event
                .as_deref(),
            inputs.visible.then_some("Pick")
        );
        if inputs.visible {
            if previous.is_some() {
                assert_eq!(runtime.focused_id(), Some(id.as_str()));
                assert!(runtime.get(&id).unwrap().checked)
            }
            assert!(Events::default().focus(&mut runtime, &id));
            runtime.set_checked(&id, true);
        }
        previous = Some(runtime);
    }
    assert!(
        program
            .render(&json!({"visible":true,"amount":0.5,"rows":["a","a"]}), None)
            .is_err()
    );
    Ok(())
}
