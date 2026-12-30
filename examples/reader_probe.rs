//! Interactive screen reader fixture. Build with --features desktop.
use canto_canvas::prelude::*;

fn probe() -> Result<App, String> {
    let ui = Ui::parse(
        "<Window><Text role='heading'>Playback</Text><Button id='mute' role='switch' aria-label='Mute audio'>Mute audio</Button><Slider id='volume' aria-label='Volume'/><Text role='status' id='status'>Sound on</Text><Button id='disabled' disabled='true'>Unavailable</Button></Window>",
        &canto_canvas::shadcn::DARK.application("Window{background:var(--cn-bg);padding:24px;gap:14px}Text,Button,Slider{height:42px;font-size:18px;color:white}Button,Slider{background:var(--cn-secondary);border-radius:8px;text-align:center}Button:checked{background:#623790}Button:focus-visible,Slider:focus-visible{border:2px solid #ffdb88}Button:disabled{color:var(--cn-muted)}"),
    )?;
    Ok(App::from_ui(ui)
        .title("Canto · Screen reader")
        .size(440, 370)
        .on_click("mute", |ui| {
            let muted = !ui.get("mute").unwrap().checked;
            ui.set_checked("mute", muted);
            ui.set_text("status", if muted { "Sound off" } else { "Sound on" });
        }))
}

fn main() -> Result<(), String> {
    probe()?.run()
}

#[cfg(all(test, feature = "desktop"))]
#[test]
fn keyboard_and_assistive_actions_agree() -> Result<(), String> {
    use accesskit::{Action, ActionRequest, Live, NodeId, Role, Toggled, TreeId};
    use canto_canvas::ui::events::{Key, NamedKey};
    let mut app = probe()?.build()?;
    let request = |id, action| ActionRequest {
        action,
        target_node: NodeId(id),
        target_tree: TreeId::ROOT,
        data: None,
    };
    for scale in [1., 1.25, 2.] {
        app.events
            .accessibility_action(&mut app.ui, request(3, Action::Focus));
        app.events
            .accessibility_action(&mut app.ui, request(3, Action::Click));
        let tree = app.ui.accessibility_tree(scale);
        assert_eq!(tree.focus, NodeId(3));
        assert_eq!(tree.nodes[2].1.role(), Role::Switch);
        assert_eq!(tree.nodes[2].1.toggled(), Some(Toggled::True));
        assert_eq!(tree.nodes[4].1.live(), Some(Live::Polite));
        assert_eq!(tree.nodes[4].1.label(), Some("Sound off"));
        app.events.key(
            &mut app.ui,
            Key::Named(NamedKey::Space),
            Default::default(),
            true,
        );
        assert_eq!(app.ui.get("status").unwrap().text, "Sound on");
        app.events.key(
            &mut app.ui,
            Key::Named(NamedKey::Tab),
            Default::default(),
            true,
        );
        assert_eq!(app.ui.focused_id(), Some("volume"));
        app.events
            .accessibility_action(&mut app.ui, request(4, Action::Increment));
        assert!(app.ui.get("volume").unwrap().value > 0.);
        app.events.key(
            &mut app.ui,
            Key::Named(NamedKey::Tab),
            Default::default(),
            true,
        );
        assert_eq!(app.ui.focused_id(), Some("mute"));
    }
    Ok(())
}
