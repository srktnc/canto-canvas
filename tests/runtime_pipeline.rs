//! Cross-module public API regression: event → signal → CSS → layout → pixels.
use canto_canvas::prelude::*;
use std::time::Duration;
#[test]
fn embedded_component_updates_styles_and_text_before_paint() -> Result<(), String> {
    let ui = Ui::parse(
        "<Window><Button id='toggle'>Toggle</Button><Text id='status'/></Window>",
        "Button{height:40px} Text{height:32px;background:#781a1a;color:white} Text.ready{height:48px;background:#188146}",
    )?;
    let ready = signal(false);
    let writer = ready.clone();
    let mut component = App::from_ui(ui)
        .size(240, 140)
        .on_click("toggle", move |_| writer.update(|b| *b = !*b))
        .setup(move |component| {
            component.bind(
                move || ready.get(),
                |ui, b| {
                    assert!(ui.toggle_class("status", "ready", b));
                    ui.set_text("status", if b { "Hazır" } else { "Bekliyor" });
                },
            );
            Ok(())
        })
        .build()?;
    let ui = &mut component.ui;
    let before = ui.software_png(240, 140, 1., Duration::ZERO)?;
    let (x, y) = ui.get("toggle").unwrap().bounds.center();
    component.events.pointer(ui, x, y, Pointer::Down);
    component.events.pointer(ui, x, y, Pointer::Up);
    assert!(component.sync());
    let ui = &mut component.ui;
    let after = ui.software_png(240, 140, 1., Duration::ZERO)?;
    assert_eq!(ui.get("status").unwrap().bounds.h, 48.);
    assert_eq!(ui.get("status").unwrap().text, "Hazır");
    assert_ne!(before, after);
    component.events.key(
        ui,
        Key::Named(NamedKey::Space),
        ModifiersState::empty(),
        true,
    );
    assert!(component.sync());
    assert_eq!(
        component.ui.software_png(240, 140, 1., Duration::ZERO)?,
        before
    );
    Ok(())
}
