//! Desktop services are opt-in. No file, menu, tray item or notification is
//! created until the application requests it from its event loop.
pub use accesskit;
pub use notify_rust::Notification;
pub use rfd::FileDialog;
#[cfg(any(target_os = "macos", target_os = "windows"))]
pub use tray_icon::{self, menu};

#[cfg(any(target_os = "macos", target_os = "windows"))]
pub fn tray(
    title: &str,
    icon: tray_icon::Icon,
    items: &[&dyn menu::IsMenuItem],
) -> Result<tray_icon::TrayIcon, Box<dyn std::error::Error>> {
    Ok(tray_icon::TrayIconBuilder::new()
        .with_icon(icon)
        .with_tooltip(title)
        .with_menu(Box::new(menu::Menu::with_items(items)?))
        .build()?)
}
pub use global_hotkey;
