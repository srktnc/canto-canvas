use bevy::{
    prelude::*,
    window::{RawHandleWrapper, WindowEvent},
};
use canto_host::{Host, Pointer};

fn main() {
    App::new()
        .add_plugins(DefaultPlugins.set(WindowPlugin {
            primary_window: Some(Window {
                title: "Canto · Bevy".into(),
                resolution: (960, 540).into(),
                ..default()
            }),
            ..default()
        }))
        .insert_non_send(None::<Host<'static>>)
        .add_systems(Update, draw)
        .run();
}

fn draw(
    window: Single<(&Window, &RawHandleWrapper)>,
    mut state: NonSendMut<Option<Host<'static>>>,
    mut events: MessageReader<WindowEvent>,
    mut cursor: Local<Option<Vec2>>,
    mut exit: MessageWriter<AppExit>,
) {
    let (window, handle) = *window;
    let host = state.get_or_insert_with(|| {
        // SAFETY: NonSendMut keeps surface creation and presentation on the main thread.
        Host::new(unsafe { handle.get_handle() }).expect("create Bevy surface")
    });
    host.viewport(
        (window.physical_width(), window.physical_height()),
        (window.width(), window.height()),
        window.scale_factor(),
    )
    .expect("layout HUD");
    for event in events.read() {
        match event {
            WindowEvent::KeyboardInput(e) if e.state.is_pressed() && !e.repeat => {
                let key = match e.key_code {
                    KeyCode::Tab => canto_host::NamedKey::Tab,
                    KeyCode::Enter => canto_host::NamedKey::Enter,
                    KeyCode::Space => canto_host::NamedKey::Space,
                    _ => continue,
                };
                host.key(key).expect("route HUD key");
            }
            WindowEvent::CursorMoved(e) => {
                *cursor = Some(e.position);
                host.pointer(e.position.x, e.position.y, Pointer::Move)
                    .unwrap();
            }
            WindowEvent::MouseButtonInput(e) if e.button == MouseButton::Left => {
                if let Some(pos) = cursor.or_else(|| window.cursor_position()) {
                    host.pointer(
                        pos.x,
                        pos.y,
                        if e.state.is_pressed() {
                            Pointer::Down
                        } else {
                            Pointer::Up
                        },
                    )
                    .unwrap();
                }
            }
            WindowEvent::WindowFocused(e) if !e.focused => {
                *cursor = None;
                host.cancel();
            }
            _ => {}
        }
    }
    host.render().expect("render HUD");
    if std::env::var_os("CANTO_SMOKE").is_some() {
        exit.write(AppExit::Success);
    }
}
