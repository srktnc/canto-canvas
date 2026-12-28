use canto_host::{Host, Pointer, Result};
use sdl3::{
    event::{Event, WindowEvent},
    keyboard::Keycode,
    mouse::MouseButton,
};

fn main() -> Result<()> {
    let sdl = sdl3::init()?;
    let video = sdl.video()?;
    let window = video
        .window("Canto · SDL3", 960, 540)
        .high_pixel_density()
        .resizable()
        .metal_view()
        .build()?;
    let mut host = Host::new(window.as_window_handles()?)?;
    let mut events = sdl.event_pump()?;
    loop {
        events.pump_events();
        let (w, h) = window.size();
        host.viewport(
            window.size_in_pixels(),
            (w as f32, h as f32),
            window.display_scale(),
        )?;
        for event in events.poll_iter() {
            match event {
                Event::Quit { .. }
                | Event::Window {
                    win_event: WindowEvent::CloseRequested,
                    ..
                }
                | Event::KeyDown {
                    keycode: Some(Keycode::Escape),
                    ..
                } => return Ok(()),
                Event::KeyDown {
                    keycode: Some(key),
                    repeat: false,
                    ..
                } => match key {
                    Keycode::Tab => host.key(canto_host::NamedKey::Tab)?,
                    Keycode::Return => host.key(canto_host::NamedKey::Enter)?,
                    Keycode::Space => host.key(canto_host::NamedKey::Space)?,
                    _ => (),
                },
                Event::MouseMotion { x, y, .. } => host.pointer(x, y, Pointer::Move)?,
                Event::MouseButtonDown {
                    mouse_btn: MouseButton::Left,
                    x,
                    y,
                    ..
                } => host.pointer(x, y, Pointer::Down)?,
                Event::MouseButtonUp {
                    mouse_btn: MouseButton::Left,
                    x,
                    y,
                    ..
                } => host.pointer(x, y, Pointer::Up)?,
                Event::Window {
                    win_event: WindowEvent::FocusLost,
                    ..
                } => host.cancel(),
                _ => {}
            }
        }
        host.render()?;
        if std::env::var_os("CANTO_SMOKE").is_some() {
            return Ok(());
        }
    }
}
