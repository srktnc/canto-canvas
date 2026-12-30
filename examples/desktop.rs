//! Two independent windows. Use --tray to opt into status area integration.
use canto_canvas::{
    desktop,
    paint::*,
    window::{self, Gpu, Scene},
};
use std::time::Instant;
use winit::{
    dpi::LogicalSize,
    event::WindowEvent,
    keyboard::{Key, NamedKey},
    window::{Window, WindowLevel},
};

struct Pane {
    canvas: Canvas,
    primary: bool,
    title: String,
    #[cfg(any(target_os = "macos", target_os = "windows"))]
    tray: Option<desktop::tray_icon::TrayIcon>,
    #[cfg(target_os = "macos")]
    menu: Option<desktop::menu::Menu>,
}
impl Pane {
    fn open(&mut self) {
        if let Some(path) = desktop::FileDialog::new().pick_file() {
            self.title = path
                .file_name()
                .unwrap_or_default()
                .to_string_lossy()
                .into_owned()
        }
    }
}
impl Scene for Pane {
    fn mounted(&mut self, _: &Window) {
        #[cfg(any(target_os = "macos", target_os = "windows"))]
        if self.primary {
            use desktop::{menu::*, tray_icon};
            let open = MenuItem::with_id("pick", "Choose file…", true, None);
            #[cfg(target_os = "macos")]
            {
                let sub = Submenu::with_items(
                    "Canto",
                    true,
                    &[
                        &open,
                        &PredefinedMenuItem::separator(),
                        &PredefinedMenuItem::quit(None),
                    ],
                )
                .unwrap();
                let menu = Menu::with_items(&[&sub]).unwrap();
                menu.init_for_nsapp();
                self.menu = Some(menu);
            }
            if std::env::args_os().any(|v| v == "--tray") {
                let icon =
                    tray_icon::Icon::from_rgba([180, 140, 255, 255].repeat(256), 16, 16).unwrap();
                let show = MenuItem::with_id("show", "Show Canto", true, None);
                match desktop::tray("Canto", icon, &[&show, &open]) {
                    Ok(t) => self.tray = Some(t),
                    Err(e) => eprintln!("Tray unavailable: {e}"),
                }
            }
        }
    }
    fn wake(&mut self, _window: &Window) -> Option<Instant> {
        #[cfg(any(target_os = "macos", target_os = "windows"))]
        if self.primary {
            while let Ok(ev) = desktop::menu::MenuEvent::receiver().try_recv() {
                match ev.id.0.as_str() {
                    "pick" => self.open(),
                    "show" => {
                        _window.set_minimized(false);
                        _window.focus_window()
                    }
                    _ => continue,
                }
                _window.request_redraw()
            }
            return Some(Instant::now() + std::time::Duration::from_millis(150));
        }
        None
    }
    fn render(&mut self, gpu: &Gpu, target: &wgpu::Texture, scale: f32) {
        self.canvas.transparent_frame(gpu, target, scale, |c, r| {
            c.rect(
                r.inset(10.),
                22.,
                &Paint::linear_gradient(
                    0.,
                    0.,
                    r.w,
                    r.h,
                    Color::hex(if self.primary { "322052" } else { "32205288" }),
                    Color::hex(if self.primary { "10111a" } else { "10111a88" }),
                ),
            );
            c.text(
                Rect::new(0., 0., r.w, r.h - 36.),
                &self.title,
                c.font(Color::white(), 24., 500., true),
                Align::Center,
            );
            let hint = if self.primary {
                "O  Open file     ·     N  Notify     ·     Drop a file"
            } else {
                "Drag to move     ·     Esc to minimize"
            };
            c.text(
                Rect::new(0., 36., r.w, r.h - 20.),
                hint,
                c.font(
                    Color::hex(canto_canvas::shadcn::DARK.muted),
                    14.,
                    500.,
                    false,
                ),
                Align::Center,
            );
        });
    }
    fn event(&mut self, w: &Window, e: WindowEvent) {
        match e {
            WindowEvent::DroppedFile(p) => {
                self.title = p
                    .file_name()
                    .unwrap_or_default()
                    .to_string_lossy()
                    .into_owned()
            }
            WindowEvent::MouseInput {
                state: winit::event::ElementState::Pressed,
                ..
            } if !self.primary => {
                let _ = w.drag_window();
            }
            WindowEvent::KeyboardInput { event, .. }
                if event.state.is_pressed() && !event.repeat =>
            {
                match event.logical_key.as_ref() {
                    Key::Character("o" | "O") => self.open(),
                    Key::Character("n" | "N") => {
                        if let Err(e) = desktop::Notification::new()
                            .summary("Canto Canvas")
                            .body("Desktop notification test")
                            .show()
                        {
                            self.title = e.to_string()
                        }
                    }
                    Key::Named(NamedKey::Escape) => w.set_minimized(true),
                    _ => return,
                }
            }
            _ => return,
        }
        w.request_redraw()
    }
}
fn main() {
    let panes = ["Desktop integration", "Floating palette"].map(|name| {
        Window::default_attributes()
            .with_title(name)
            .with_inner_size(LogicalSize::new(480, 240))
    });
    let [main, palette] = panes;
    window::run_windows(
        vec![
            main,
            palette
                .with_transparent(true)
                .with_window_level(WindowLevel::AlwaysOnTop)
                .with_decorations(false)
                .with_position(winit::dpi::LogicalPosition::new(80, 140)),
        ],
        |gpu, i| Pane {
            canvas: Canvas::new(gpu),
            primary: i == 0,
            title: if i == 0 {
                "Canto Desktop"
            } else {
                "Floating palette"
            }
            .into(),
            #[cfg(any(target_os = "macos", target_os = "windows"))]
            tray: None,
            #[cfg(target_os = "macos")]
            menu: None,
        },
    )
    .unwrap();
}
