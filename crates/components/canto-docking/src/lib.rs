use canto_core::Rect;
mod docking;
pub use docking::{DockLayout, DockView, DockWindows, NodeRef, Placement};
#[derive(Default, Clone, Copy, Debug, PartialEq, serde::Serialize, serde::Deserialize)]
pub enum Dock {
    #[default]
    Left,
    Right,
    Top,
    Bottom,
}
impl Dock {
    pub fn vertical(self) -> bool {
        matches!(self, Self::Top | Self::Bottom)
    }
    pub fn reversed(self) -> bool {
        matches!(self, Self::Right | Self::Bottom)
    }
    pub fn parts(self, r: Rect, fraction: f32) -> (Rect, Rect, Rect) {
        let axis = if self.vertical() { r.h } else { r.w };
        let span = (axis - 10.).max(0.);
        let n = span * fraction.clamp(0.1, 0.9);
        let split = if self.reversed() { span - n } else { n };
        let rect = |offset, size| {
            if self.vertical() {
                Rect {
                    y: r.y + offset,
                    h: size,
                    ..r
                }
            } else {
                Rect {
                    x: r.x + offset,
                    w: size,
                    ..r
                }
            }
        };
        let a = rect(0., split);
        let b = rect(split + 10., span - split);
        let divider = rect(split, 10.);
        if self.reversed() {
            (b, a, divider)
        } else {
            (a, b, divider)
        }
    }
}
