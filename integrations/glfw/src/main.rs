mod model;
mod viewer;
use canto_host::{Host, Pointer, Result};
use glfw::{Action, Key, MouseButton, WindowEvent};

fn main() -> Result<()> {
    let mut glfw = glfw::init(glfw::fail_on_errors)?;
    glfw.window_hint(glfw::WindowHint::ClientApi(glfw::ClientApiHint::NoApi));
    let (mut window, events) = glfw
        .create_window(960, 540, "Canto · GLFW", glfw::WindowMode::Windowed)
        .ok_or("GLFW could not open a window")?;
    window.set_all_polling(true);
    let mut host = Host::new(&window)?;
    let faces = if let Some(path) = std::env::args_os().nth(1) {
        model::load(std::path::Path::new(&path))?
    } else {
        // Eight triangular faces of a unit octahedron.
        use glam::Vec3;
        let ring = [Vec3::X, Vec3::Z, -Vec3::X, -Vec3::Z, Vec3::X];
        ring.windows(2)
            .flat_map(|edge| [[edge[0], edge[1], Vec3::Y], [edge[1], edge[0], -Vec3::Y]])
            .collect()
    };
    let mut viewer = viewer::Viewer::new(host.device(), host.format(), faces);
    let mut dragging = false;
    let mut cursor = window.get_cursor_pos();
    while !window.should_close() {
        glfw.poll_events();
        let (w, h) = window.get_size();
        let (pw, ph) = window.get_framebuffer_size();
        host.viewport(
            (pw.max(0) as u32, ph.max(0) as u32),
            (w as f32, h as f32),
            window.get_content_scale().0,
        )?;
        for (_, event) in glfw::flush_messages(&events) {
            match event {
                WindowEvent::Close | WindowEvent::Key(Key::Escape, _, Action::Press, _) => {
                    return Ok(());
                }
                WindowEvent::CursorPos(x, y) => {
                    if dragging {
                        viewer.yaw -= (x - cursor.0) as f32 * 0.01;
                        viewer.pitch =
                            (viewer.pitch + (y - cursor.1) as f32 * 0.01).clamp(-1.5, 1.5);
                    }
                    cursor = (x, y);
                    host.pointer(x as f32, y as f32, Pointer::Move)?;
                }
                WindowEvent::MouseButton(MouseButton::Button1, action, _) => {
                    if action == Action::Press
                        && w > 0
                        && h > 0
                        && !host.over_button(cursor.0 as f32, cursor.1 as f32)
                    {
                        viewer.click = Some(glam::Vec2::new(
                            2. * cursor.0 as f32 / w as f32 - 1.,
                            1. - 2. * cursor.1 as f32 / h as f32,
                        ));
                    }
                    host.pointer(
                        cursor.0 as f32,
                        cursor.1 as f32,
                        if action == Action::Press {
                            Pointer::Down
                        } else {
                            Pointer::Up
                        },
                    )?;
                }
                WindowEvent::MouseButton(MouseButton::Button2, action, _) => {
                    dragging = action == Action::Press
                }
                WindowEvent::Scroll(_, delta) => {
                    viewer.distance = (viewer.distance - delta as f32 * 0.2).clamp(1.2, 12.)
                }
                WindowEvent::Focus(false) => {
                    dragging = false;
                    host.cancel();
                }
                _ => {}
            }
        }
        host.render_with(|d, q, e, t, play| viewer.draw(d, q, e, t, play))?;
        if std::env::var_os("CANTO_SMOKE").is_some() {
            break;
        }
    }
    Ok(())
}
