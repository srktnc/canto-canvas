//! Native effects and positioning for window hosts using the desktop feature.
//! Compositor effects apply to the whole window, independently of CSS filters.
use std::time::{Duration, Instant};
use winit::{
    dpi::{LogicalSize, PhysicalPosition},
    window::{Window, WindowAttributes, WindowLevel},
};

#[derive(Debug, Default, Copy, Clone, Eq, PartialEq)]
pub enum Backdrop {
    #[default]
    Clear,
    Blur,
    Glass,
    Acrylic,
    Mica,
}
impl Backdrop {
    /// Requests a native backdrop. Returns the material actually selected.
    pub fn apply(self, w: &Window, radius: f64) -> Result<Self, String> {
        if self == Self::Clear {
            return Ok(self);
        }
        #[cfg(target_os = "macos")]
        {
            use window_vibrancy::*;
            if self == Self::Glass
                && apply_liquid_glass(w, LiquidGlassOptions::default().radius(radius)).is_ok()
            {
                return Ok(Self::Glass);
            }
            if matches!(self, Self::Mica | Self::Acrylic) {
                return Err("Windows material requested on macOS".into());
            }
            apply_vibrancy(
                w,
                NSVisualEffectMaterial::Popover,
                Some(NSVisualEffectState::Active),
                Some(radius),
            )
            .map_err(|e| e.to_string())?;
            Ok(Self::Blur)
        }
        #[cfg(target_os = "windows")]
        {
            let _ = radius;
            if self == Self::Mica {
                window_vibrancy::apply_mica(w, Some(true)).map_err(|e| e.to_string())?;
                Ok(Self::Mica)
            } else {
                window_vibrancy::apply_acrylic(w, Some((27, 24, 44, 90)))
                    .map_err(|e| e.to_string())?;
                Ok(Self::Acrylic)
            }
        }
        #[cfg(not(any(target_os = "macos", target_os = "windows")))]
        {
            let _ = radius;
            if matches!(self, Self::Mica | Self::Acrylic) {
                return Err("Windows material requested on another platform".into());
            }
            w.set_blur(true);
            Ok(Self::Blur)
        }
    }
}

pub struct Panel {
    pub attributes: WindowAttributes,
    pub backdrop: Backdrop,
    pub radius: f64,
}
impl Panel {
    /// Parse just the window attributes. The same source can be passed to Ui::parse.
    pub fn from_ui(xml: &str) -> Result<Self, String> {
        let doc = roxmltree::Document::parse(xml).map_err(|e| e.to_string())?;
        let root = doc.root_element();
        if !root.has_tag_name("Window") {
            return Err("expected Window root".into());
        }
        let flag = |name: &str, default: bool| match root.attribute(name) {
            Some("true") => Ok(true),
            Some("false") => Ok(false),
            None => Ok(default),
            _ => Err(format!("invalid {name}")),
        };
        let n = |name: &str, default: f64| match root.attribute(name) {
            Some(s) => s
                .parse::<f64>()
                .ok()
                .filter(|v| v.is_finite() && *v >= 0. && *v <= 16384.)
                .ok_or_else(|| format!("invalid {name}")),
            None => Ok(default),
        };
        let backdrop = match root.attribute("backdrop").unwrap_or("clear") {
            "blur" => Backdrop::Blur,
            "glass" => Backdrop::Glass,
            "acrylic" => Backdrop::Acrylic,
            "mica" => Backdrop::Mica,
            "clear" => Backdrop::Clear,
            _ => return Err("unknown backdrop".into()),
        };
        let transparent = flag("transparent", backdrop != Backdrop::Clear)?;
        if !transparent && backdrop != Backdrop::Clear {
            return Err("a backdrop needs a transparent window".into());
        }
        let attrs = Window::default_attributes()
            .with_title(root.attribute("title").unwrap_or("Canto"))
            .with_transparent(transparent)
            .with_window_level(if flag("always-on-top", false)? {
                WindowLevel::AlwaysOnTop
            } else {
                WindowLevel::Normal
            })
            .with_decorations(flag("decorations", true)?)
            .with_resizable(flag("resizable", true)?)
            .with_inner_size(LogicalSize::new(
                n("width", 640.)?.max(1.),
                n("height", 400.)?.max(1.),
            ));
        #[cfg(target_os = "macos")]
        let attrs = {
            use winit::platform::macos::WindowAttributesExtMacOS;
            attrs
                .with_has_shadow(flag("shadow", true)?)
                .with_accepts_first_mouse(true)
        };
        Ok(Self {
            attributes: attrs,
            backdrop,
            radius: n("radius", 20.)?,
        })
    }
}

fn constrain(value: i32, origin: i32, span: u32, extent: u32, snap: i32) -> i32 {
    let last = origin.saturating_add(span.saturating_sub(extent) as i32);
    if value <= origin.saturating_add(snap) {
        origin
    } else if value >= last.saturating_sub(snap) {
        last
    } else {
        value
    }
}

#[cfg(any(target_os = "macos", target_os = "windows"))]
fn cursor(w: &Window) -> Option<PhysicalPosition<i32>> {
    use mouse_position::mouse_position::Mouse;
    let Mouse::Position { x, y } = Mouse::get_mouse_position() else {
        return None;
    };
    let factor = if cfg!(target_os = "macos") {
        w.scale_factor()
    } else {
        1.
    };
    Some(PhysicalPosition::new(
        (x as f64 * factor).round() as i32,
        (y as f64 * factor).round() as i32,
    ))
}
#[cfg(not(any(target_os = "macos", target_os = "windows")))]
fn cursor(_: &Window) -> Option<PhysicalPosition<i32>> {
    None
}

/// Place the panel at the pointer where supported. Fall back to monitor center.
pub fn place(w: &Window) {
    let pos = cursor(w);
    let Some(display) = w
        .available_monitors()
        .find(|m| {
            pos.is_some_and(|p| {
                let o = m.position();
                let s = m.size();
                (o.x..o.x + s.width as i32).contains(&p.x)
                    && (o.y..o.y + s.height as i32).contains(&p.y)
            })
        })
        .or_else(|| w.current_monitor())
        .or_else(|| w.primary_monitor())
    else {
        return;
    };
    let o = display.position();
    let s = display.size();
    let b = w.outer_size();
    let p = pos.unwrap_or(PhysicalPosition::new(
        o.x + (s.width / 2) as i32,
        o.y + (s.height / 2) as i32,
    ));
    w.set_outer_position(PhysicalPosition::new(
        constrain(p.x - (b.width / 2) as i32, o.x, s.width, b.width, 0),
        constrain(p.y - (b.height / 4) as i32, o.y, s.height, b.height, 0),
    ));
}
/// Call after a drag ends. The threshold is expressed in logical pixels.
pub fn snap(w: &Window, threshold: f64) {
    let (Some(m), Ok(p)) = (w.current_monitor(), w.outer_position()) else {
        return;
    };
    let origin = m.position();
    let size = m.size();
    let s = w.outer_size();
    let t = (threshold * w.scale_factor()).round() as i32;
    let pos = PhysicalPosition::new(
        constrain(p.x, origin.x, size.width, s.width, t),
        constrain(p.y, origin.y, size.height, s.height, t),
    );
    if pos != p {
        w.set_outer_position(pos)
    }
}

/// Restore input when the pointer returns from a click-through region.
/// Call from Scene::wake. Keep a reachable, interactive handle.
#[derive(Default)]
pub struct HitRegion {
    ignoring: bool,
    next: Option<Instant>,
}
impl HitRegion {
    pub fn poll(&mut self, w: &Window, hit: impl FnOnce(f32, f32) -> bool) -> Option<Instant> {
        let now = Instant::now();
        if self.next.is_some_and(|deadline| now < deadline) {
            return self.next;
        }
        let (Some(p), Ok(origin)) = (cursor(w), w.inner_position()) else {
            if self.ignoring {
                let _ = w.set_cursor_hittest(true);
                self.ignoring = false
            }
            self.next = None;
            return None;
        };
        let scale = w.scale_factor() as f32;
        let ignore = !hit(
            (p.x - origin.x) as f32 / scale,
            (p.y - origin.y) as f32 / scale,
        );
        if ignore != self.ignoring && w.set_cursor_hittest(!ignore).is_ok() {
            self.ignoring = ignore;
        }
        self.next = Some(now + Duration::from_millis(24));
        self.next
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn window_flags_and_edges() {
        assert!(Panel::from_ui("<Window backdrop='glass' transparent='false'/>").is_err());
        let a = Panel::from_ui("<Window backdrop='glass' decorations='false'/>").unwrap();
        assert!(a.attributes.transparent && !a.attributes.decorations);
        assert_eq!(constrain(-1915, -1920, 1920, 600, 12), -1920);
        assert_eq!(constrain(-605, -1920, 1920, 600, 12), -600);
        assert_eq!(constrain(500, 0, 320, 640, 0), 0);
    }
}
