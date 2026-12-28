mod export;
mod gizmo;
use gizmo::Mode;
mod material;
mod model;
mod rig;
mod viewer;
use canto_host::{Host, Pointer, Result};
use glfw::{Action, Key, MouseButton, WindowEvent};

fn main() -> Result<()> {
    if std::env::args_os().nth(1).as_deref() == Some(std::ffi::OsStr::new("--export")) {
        return export::run(std::env::args_os().skip(2).collect());
    }
    glfw::init_hint(glfw::InitHint::CocoaChdirResources(false));
    let mut glfw = glfw::init(glfw::fail_on_errors)?;
    glfw.window_hint(glfw::WindowHint::ClientApi(glfw::ClientApiHint::NoApi));
    let (mut window, events) = glfw
        .create_window(960, 540, "Canto Viewport", glfw::WindowMode::Windowed)
        .ok_or("GLFW could not open a window")?;
    window.set_size_limits(Some(540), Some(360), None, None);
    window.set_all_polling(true);
    let mut host = Host::new(&window)?;
    let faces = if let Some(path) = std::env::args_os().nth(1) {
        model::load(std::path::Path::new(&path))?
    } else {
        // Eight triangular faces of a unit octahedron.
        use glam::Vec3;
        let ring = [Vec3::X, Vec3::Z, -Vec3::X, -Vec3::Z, Vec3::X];
        model::Scene::single(
            ring.windows(2)
                .flat_map(|edge| [[edge[0], edge[1], Vec3::Y], [edge[1], edge[0], -Vec3::Y]])
                .collect(),
        )
    };
    let mut viewer = viewer::Viewer::new(host.device(), host.queue(), host.format(), faces);
    let mut dragging = false;
    let mut load_error = false;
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
                WindowEvent::Key(Key::Escape, _, Action::Press, _) if viewer.gizmo().active() => {
                    viewer.gizmo_mut().cancel()
                }
                WindowEvent::Key(key, _, Action::Press, _) if key != Key::Escape => match key {
                    Key::Tab => host.key(canto_host::NamedKey::Tab)?,
                    Key::Enter => host.key(canto_host::NamedKey::Enter)?,
                    Key::Space => host.key(canto_host::NamedKey::Space)?,
                    Key::LeftBracket => viewer.cycle(false),
                    Key::RightBracket => viewer.cycle(true),
                    Key::N => viewer.next_clip(host.playing()),
                    Key::Comma => viewer.step_clip(-1),
                    Key::Period => viewer.step_clip(1),
                    Key::P => viewer.pbr = !viewer.pbr,
                    Key::W => viewer.gizmo_mut().mode(Mode::Move),
                    Key::E => viewer.gizmo_mut().mode(Mode::Rotate),
                    Key::R => viewer.gizmo_mut().mode(Mode::Scale),
                    Key::Z | Key::Y => viewer.gizmo_mut().history(key == Key::Y),
                    Key::F => viewer.gizmo_mut().reset(),
                    _ => (),
                },
                WindowEvent::Close | WindowEvent::Key(Key::Escape, _, Action::Press, _) => {
                    return Ok(());
                }
                WindowEvent::FileDrop(paths) => {
                    if let Some(path) = paths.first() {
                        match model::load(path) {
                            Ok(faces) => {
                                dragging = false;
                                host.cancel();
                                viewer = viewer::Viewer::new(
                                    host.device(),
                                    host.queue(),
                                    host.format(),
                                    faces,
                                );
                                load_error = false;
                            }
                            Err(error) => {
                                eprintln!("Cannot open model: {error}");
                                load_error = true;
                            }
                        }
                    }
                }
                WindowEvent::CursorPos(x, y) => {
                    if dragging && !viewer.gizmo().active() {
                        viewer.yaw -= (x - cursor.0) as f32 * 0.01;
                        viewer.pitch =
                            (viewer.pitch + (y - cursor.1) as f32 * 0.01).clamp(-1.5, 1.5);
                    }
                    cursor = (x, y);
                    viewer.gizmo_mut().motion(host.logical(cursor).0.into());
                    host.pointer(x as f32, y as f32, Pointer::Move)?;
                }
                WindowEvent::MouseButton(MouseButton::Button1, action, _) => {
                    if action == Action::Press
                        && w > 0
                        && h > 0
                        && !host.over_button(cursor.0 as f32, cursor.1 as f32)
                    {
                        let (p, size) = host.logical(cursor);
                        viewer.press(p.into(), size.into());
                    } else if action == Action::Release {
                        viewer.gizmo_mut().release();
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
                WindowEvent::Scroll(_, delta) if !viewer.gizmo().active() => {
                    viewer.distance = (viewer.distance - delta as f32 * 0.2).clamp(1.2, 12.)
                }
                WindowEvent::Focus(false)
                | WindowEvent::FramebufferSize(..)
                | WindowEvent::ContentScale(..) => {
                    viewer.gizmo_mut().cancel();
                    dragging = false;
                    host.cancel();
                }
                _ => {}
            }
        }
        host.render_layers(|d, q, e, t, play| {
            viewer.draw(d, q, e, t, play);
            |c, r| {
                viewer.controls(c, r);
                if load_error {
                    use canto_host::paint::{Align, Color, Paint, Rect};
                    let area = Rect::new((r.w - 340.) * 0.5, 66., 340., 32.);
                    c.rect(area, 8., &Paint::color(Color::hex("772737")));
                    c.text(
                        area,
                        "Cannot open file. Drop a valid glTF or GLB.",
                        c.font(Color::white(), 13., 520., false),
                        Align::Center,
                    );
                }
            }
        })?;
        if std::env::var_os("CANTO_SMOKE").is_some() {
            break;
        }
    }
    Ok(())
}
