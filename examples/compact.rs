//! One runtime component. Run with cargo run --example compact.
use canto_canvas::{compiler::Program, prelude::*};
use serde_json::json;

fn output() -> Result<App, String> {
    let model = signal(json!({"gain":0.5,"muted":false}));
    let program = Program::parse(
        r#"<Component theme="dark" props="gain:f32,muted:bool">
          <Window>
            <Text class="cc-heading">Output level</Text>
            <Slider id="gain" bind-value="gain"/>
            <Text>Gain {gain}</Text>
            <Button id="mute" bind-checked="muted">Mute</Button>
            <Text if="muted">Output muted</Text>
          </Window>
        </Component>"#,
        &canto_canvas::shadcn::DARK.application("Window{padding:32px;gap:16px} Text{height:32px} Slider,Button{height:40px}
         Button{background:var(--cc-panel);border-radius:8px} Button:checked{background:var(--cn-danger);color:var(--cn-bg)}"),
    )?;
    Ok(program.app(model).size(440, 320).title("Canto · Output"))
}
fn main() -> Result<(), String> {
    output()?.run()
}

#[test]
fn button_toggles_conditional_status() -> Result<(), String> {
    let mut app = output()?.build()?;
    for visible in [true, false] {
        let (x, y) = app.ui.get("mute").unwrap().bounds.center();
        app.events.pointer(&mut app.ui, x, y, Pointer::Down);
        app.events.pointer(&mut app.ui, x, y, Pointer::Up);
        assert!(app.try_sync()?);
        assert_eq!(
            app.ui.elements().iter().any(|el| el.text == "Output muted"),
            visible
        );
    }
    Ok(())
}
