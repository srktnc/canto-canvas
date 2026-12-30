//! Shared primitives for immediate canvas widgets.
use canto_paint::{Align, Canvas, Color, Rect};
/// Colors may be shared by several panels.
#[derive(Clone, Copy)]
pub struct Theme {
    pub ink: Color,
    pub muted: Color,
    pub panel: Color,
    pub surface: Color,
    pub hover: Color,
    pub accent: Color,
    pub dark: Color,
}
impl Default for Theme {
    fn default() -> Self {
        Self {
            ink: Color::hex("f1effc"),
            muted: Color::hex("a8abc0"),
            panel: Color::hex("1a1b25"),
            surface: Color::hex("292a39"),
            hover: Color::hex("3d3c56"),
            accent: Color::hex("bcabff"),
            dark: Color::hex("1a1430"),
        }
    }
}

pub type Target = (u64, usize);

/// Input snapshot for the current panel traversal.
#[derive(Clone, Copy, Default)]
pub struct Input {
    pub pointer: (f32, f32),
    pub pressed_at: (f32, f32),
    pub drag: Option<Target>,
    pub click: Option<Target>,
    pub shift: bool,
}

/// The host owns input dispatch, focus tracking and canvas lifetime.
pub trait Panel {
    fn theme(&self) -> Theme;
    fn input(&self) -> Input;
    fn canvas(&mut self) -> &mut Canvas;
    fn hit(&mut self, key: Target, r: Rect) -> bool;
    fn hot(&self, key: Target, r: Rect) -> bool;
    fn fill(&mut self, r: Rect, radius: f32, ink: Color);
    fn text(&mut self, r: Rect, value: &str, ink: Color, size: f32, align: Align);
    fn label(&mut self, r: Rect, value: &str);
    fn slider(&mut self, id: u64, r: Rect, value: &mut f32) -> bool;
}
