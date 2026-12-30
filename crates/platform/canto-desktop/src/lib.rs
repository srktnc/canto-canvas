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

/// Logical coordinates relative to a named display. Restore on a fallback
/// display if the original monitor was disconnected.
#[derive(Debug, Clone, serde::Serialize, serde::Deserialize)]
pub struct WindowPlacement {
    pub monitor: Option<String>,
    pub offset: [f64; 2],
    pub size: [f64; 2],
    pub maximized: bool,
}
impl WindowPlacement {
    pub fn capture(window: &winit::window::Window) -> Option<Self> {
        let monitor = window.current_monitor()?;
        let p = window.outer_position().ok()?;
        let origin = monitor.position();
        let scale = monitor.scale_factor();
        let size = window.inner_size().to_logical::<f64>(scale);
        Some(Self {
            monitor: monitor.name(),
            offset: [
                (p.x as f64 - origin.x as f64) / scale,
                (p.y as f64 - origin.y as f64) / scale,
            ],
            size: [size.width, size.height],
            maximized: window.is_maximized(),
        })
    }
    fn fit(&self, origin: [i32; 2], area: [u32; 2], scale: f64) -> Option<([i32; 2], [u32; 2])> {
        if !scale.is_finite()
            || scale <= 0.
            || self.offset.iter().any(|x| !x.is_finite())
            || self.size.iter().any(|x| !x.is_finite() || *x <= 0.)
            || area.contains(&0)
        {
            return None;
        }
        let mut pos = origin;
        let mut size = area;
        for i in 0..2 {
            size[i] = ((self.size[i] * scale).round() as u32).clamp(1, area[i]);
            let travel = (area[i] - size[i]).min(i32::MAX as u32) as i32;
            pos[i] = origin[i]
                .saturating_add(((self.offset[i] * scale).round() as i32).clamp(0, travel));
        }
        Some((pos, size))
    }
    /// Best effort. Some compositors retain control of window position.
    pub fn restore(&self, w: &winit::window::Window) -> bool {
        let Some(m) = w
            .available_monitors()
            .find(|m| self.monitor.is_some() && m.name() == self.monitor)
            .or_else(|| w.current_monitor())
            .or_else(|| w.primary_monitor())
        else {
            return false;
        };
        let o = m.position();
        let s = m.size();
        let Some(([x, y], [width, height])) =
            self.fit([o.x, o.y], [s.width, s.height], m.scale_factor())
        else {
            return false;
        };
        w.set_maximized(false);
        w.set_outer_position(winit::dpi::PhysicalPosition::new(x, y));
        let _ = w.request_inner_size(winit::dpi::PhysicalSize::new(width, height));
        if self.maximized {
            w.set_maximized(true)
        }
        true
    }
}
#[test]
fn placement_handles_disconnected_displays_and_scale_changes() {
    let mut p = WindowPlacement {
        monitor: None,
        offset: [999., -90.],
        size: [400., 800.],
        maximized: false,
    };
    assert_eq!(
        p.fit([-1920, 0], [1920, 1080], 2.),
        Some(([-800, 0], [800, 1080]))
    );
    p.offset[0] = f64::NAN;
    assert!(p.fit([0, 0], [100, 100], 1.).is_none());
}

#[test]
fn fractional_dpi_restores_logical_bounds_on_mixed_monitors() {
    let p = WindowPlacement {
        monitor: Some("Display 2".into()),
        offset: [80., 24.],
        size: [720., 520.],
        maximized: false,
    };
    assert_eq!(
        p.fit([-1920, -120], [1920, 1080], 1.25),
        Some(([-1820, -90], [900, 650]))
    );
    assert_eq!(
        p.fit([2560, 0], [1920, 1080], 1.5),
        Some(([2680, 36], [1080, 780]))
    );
    assert_eq!(p.fit([0, 0], [0, 1080], 1.5), None);
}

pub mod panel;
