//! Immediate controls for custom Canvas regions in a retained `.ui` view.
//!
//! Supply a stable, distinct numeric ID per control and keep the values in
//! your model. Feed events to [Widgets::event], then rebuild controls in
//! [Widgets::draw]. The previous frame's hit map is used to route input.
use canto_events::Pointer;
use canto_paint::*;
use winit::{
    event::{MouseButton, WindowEvent},
    keyboard::{Key, NamedKey},
    window::Window,
};

use canto_primitives::Target;
pub use canto_primitives::Theme;
impl canto_primitives::Panel for Panel<'_> {
    fn theme(&self) -> Theme {
        self.theme
    }
    fn input(&self) -> canto_primitives::Input {
        canto_primitives::Input {
            pointer: self.state.pointer,
            pressed_at: self.state.pressed_at,
            drag: self.state.drag,
            click: self.state.click,
            shift: self.state.shift,
        }
    }
    fn canvas(&mut self) -> &mut Canvas {
        self.canvas
    }
    fn hit(&mut self, key: Target, r: Rect) -> bool {
        Panel::hit(self, key, r)
    }
    fn hot(&self, key: Target, r: Rect) -> bool {
        Panel::hot(self, key, r)
    }
    fn fill(&mut self, r: Rect, radius: f32, ink: Color) {
        Panel::fill(self, r, radius, ink)
    }
    fn text(&mut self, r: Rect, value: &str, ink: Color, size: f32, align: Align) {
        Panel::text(self, r, value, ink, size, align)
    }
    fn label(&mut self, r: Rect, value: &str) {
        Panel::label(self, r, value)
    }
    fn slider(&mut self, id: u64, r: Rect, value: &mut f32) -> bool {
        Panel::slider(self, id, r, value)
    }
}

struct Hit {
    key: Target,
    bounds: Rect,
}

use canto_behavior::contains;

/// Holds input state only. Mutations happen on activation or an active drag.
#[derive(Default)]
pub struct Widgets {
    pub theme: Theme,
    pointer: (f32, f32),
    pressed_at: (f32, f32),
    dock_preview: Option<Rect>,
    hits: Vec<Hit>,
    down: Option<Target>,
    click: Option<Target>,
    focus: Option<Target>,
    popup: Option<u64>,
    highlight: usize,
    menu_len: usize,
    page: usize,
    shift: bool,
    step: i32,
    drag: Option<Target>,
    tooltip: Option<String>,
    menu: Option<Menu>,
}
struct Menu {
    id: u64,
    anchor: Rect,
    items: Vec<String>,
    current: usize,
    first: usize,
}

impl Widgets {
    fn at(&self) -> Option<Target> {
        self.hits
            .iter()
            .rev()
            .find(|h| contains(h.bounds, self.pointer))
            .map(|h| h.key)
    }
    pub fn pointer(&mut self, x: f32, y: f32, phase: Pointer) -> bool {
        self.pointer = (x, y);
        let under = self.at();
        match phase {
            Pointer::Down => {
                if let Some(id) = self.popup
                    && under.is_none_or(|k| k.0 != id)
                {
                    self.popup = None;
                    self.down = None;
                    self.focus = None;
                    return true;
                }
                self.pressed_at = (x, y);
                self.down = under;
                self.focus = under;
                self.drag = under;
            }
            Pointer::Up => {
                if self.down == under {
                    self.click = under
                }
                self.drag = self.down;
                self.down = None;
            }
            Pointer::Move => self.drag = self.down,
        }
        under.is_some() || self.drag.is_some()
    }
    /// Enumerate visible targets for a host accessibility tree. The host
    /// supplies role and label from its model. Bounds are logical pixels.
    /// A popup temporarily excludes targets outside its control.
    pub fn targets(&self) -> impl Iterator<Item = (u64, usize, Rect, bool)> + '_ {
        self.hits
            .iter()
            .filter(|hit| self.popup.is_none_or(|id| hit.key.0 == id))
            .map(|hit| {
                (
                    hit.key.0,
                    hit.key.1,
                    hit.bounds,
                    self.focus == Some(hit.key),
                )
            })
    }

    /// Route an accessibility focus or default action through the keyboard
    /// path. A stale target cannot activate a replacement outside the popup.
    pub fn focus_target(&mut self, id: u64, part: usize, activate: bool) -> bool {
        if !self.targets().any(|(key, n, _, _)| (key, n) == (id, part)) {
            return false;
        }
        self.focus = Some((id, part));
        self.down = None;
        self.drag = None;
        self.step = 0;
        self.click = activate.then_some((id, part));
        if self.popup == Some(id) && part > 0 {
            self.highlight = part - 1;
        }
        true
    }
    pub fn focused(&self) -> Option<u64> {
        self.focus.map(|v| v.0)
    }
    /// Value changes may require a second paint for controls drawn earlier.
    pub fn has_pending_input(&self) -> bool {
        self.click.is_some() || self.drag.is_some() || self.step != 0
    }
    pub fn is_open(&self) -> bool {
        self.popup.is_some()
    }
    pub fn clear_focus(&mut self) {
        self.down = None;
        self.focus = None;
        self.click = None;
        self.drag = None;
        self.popup = None;
        self.step = 0;
    }
    pub fn cursor(&self) -> (f32, f32) {
        self.pointer
    }
    fn next_focus(&mut self) {
        let n = self.hits.len();
        if n == 0 {
            return;
        }
        let index = self.hits.iter().position(|h| Some(h.key) == self.focus);
        let Some(next) = canto_behavior::next_focus(n, index, self.shift) else {
            return;
        };
        self.focus = Some(self.hits[next].key);
    }
    /// Route logical keyboard input without requiring a native window.
    pub fn key(&mut self, key: NamedKey, shift: bool, repeat: bool) -> bool {
        self.shift = shift;
        if let Some(id) = self.popup {
            let last = self.menu_len.saturating_sub(1);
            match key {
                NamedKey::Home => self.highlight = 0,
                NamedKey::End => self.highlight = last,
                NamedKey::ArrowDown => self.highlight = (self.highlight + 1).min(last),
                NamedKey::ArrowUp => self.highlight = self.highlight.saturating_sub(1),
                NamedKey::PageDown => {
                    self.highlight = self.highlight.saturating_add(self.page).min(last)
                }
                NamedKey::PageUp => self.highlight = self.highlight.saturating_sub(self.page),
                NamedKey::Enter | NamedKey::Space if !repeat => {
                    self.click = Some((id, self.highlight + 1))
                }
                NamedKey::Escape | NamedKey::Tab => {
                    self.popup = None;
                    self.click = None;
                    self.focus = Some((id, 0));
                    self.hits.retain(|hit| hit.key.0 != id || hit.key.1 == 0);
                    if key == NamedKey::Tab {
                        self.next_focus()
                    }
                }
                _ => return false,
            }
            return true;
        }
        match key {
            NamedKey::Tab if !self.hits.is_empty() => self.next_focus(),
            NamedKey::Tab => return false,
            NamedKey::Escape => self.clear_focus(),
            NamedKey::Enter | NamedKey::Space if self.focus.is_some() && !repeat => {
                self.click = self.focus
            }
            NamedKey::ArrowRight | NamedKey::ArrowUp if self.focus.is_some() => {
                self.step = self.step.saturating_add(1)
            }
            NamedKey::ArrowLeft | NamedKey::ArrowDown if self.focus.is_some() => {
                self.step = self.step.saturating_sub(1)
            }
            _ => return false,
        }
        true
    }
    pub fn event(&mut self, w: &Window, event: &WindowEvent) -> bool {
        let used = match event {
            WindowEvent::ModifiersChanged(m) => {
                self.shift = m.state().shift_key();
                return false;
            }
            WindowEvent::CursorMoved { position, .. } => {
                let pos = position.to_logical::<f32>(w.scale_factor());
                self.pointer(pos.x, pos.y, Pointer::Move)
            }
            WindowEvent::MouseInput {
                button: MouseButton::Left,
                state,
                ..
            } => self.pointer(
                self.pointer.0,
                self.pointer.1,
                if state.is_pressed() {
                    Pointer::Down
                } else {
                    Pointer::Up
                },
            ),
            WindowEvent::Focused(false) => {
                self.clear_focus();
                false
            }
            WindowEvent::CursorLeft { .. } => {
                self.pointer = (-1., -1.);
                self.down = None;
                self.drag = None;
                false
            }
            WindowEvent::MouseWheel { delta, .. } if self.popup.is_some() => {
                let y = match delta {
                    winit::event::MouseScrollDelta::LineDelta(_, v) => *v,
                    winit::event::MouseScrollDelta::PixelDelta(p) => p.y as f32,
                };
                if y == 0. {
                    return false;
                }
                self.key(
                    if y > 0. {
                        NamedKey::ArrowUp
                    } else {
                        NamedKey::ArrowDown
                    },
                    false,
                    false,
                )
            }
            WindowEvent::KeyboardInput { event, .. } if event.state.is_pressed() => {
                let Key::Named(key) = event.logical_key else {
                    return false;
                };
                let handled = self.key(key, self.shift, event.repeat);
                if !handled {
                    return false;
                }
                handled
            }
            _ => return false,
        };
        w.request_redraw();
        used
    }

    /// Call once per frame for this group, including its optional overlay.
    pub fn draw<T>(
        &mut self,
        c: &mut Canvas,
        area: Rect,
        draw: impl FnOnce(&mut Panel<'_>) -> T,
    ) -> T {
        self.hits.clear();
        self.menu = None;
        self.tooltip = None;
        let mut panel = Panel {
            theme: self.theme,
            canvas: c,
            state: self,
            area,
        };
        let output = draw(&mut panel);
        panel.overlays();
        if let Some(focus) = self.focus
            && !self.hits.iter().any(|h| h.key == focus)
        {
            self.focus = None;
        }
        self.drag = None;
        self.click = None;
        self.step = 0;
        output
    }
}

pub struct Panel<'a> {
    pub theme: Theme,
    pub canvas: &'a mut Canvas,
    pub area: Rect,
    state: &'a mut Widgets,
}
impl Panel<'_> {
    fn hit(&mut self, key: Target, r: Rect) -> bool {
        self.state.hits.push(Hit { key, bounds: r });
        self.state.click == Some(key)
    }
    fn hot(&self, key: Target, r: Rect) -> bool {
        self.state.popup.is_none_or(|id| id == key.0)
            && (contains(r, self.state.pointer) || self.state.focus == Some(key))
    }
    fn step(&self, id: u64) -> i32 {
        if self.state.focused() == Some(id) {
            self.state.step
        } else {
            0
        }
    }
    pub fn fill(&mut self, r: Rect, radius: f32, ink: Color) {
        self.canvas.rect(r, radius, &Paint::color(ink));
    }
    pub fn text(&mut self, r: Rect, value: &str, ink: Color, size: f32, align: Align) {
        self.canvas.vg.save();
        self.canvas.vg.intersect_scissor(r.x, r.y, r.w, r.h);
        self.canvas
            .text(r, value, self.canvas.font(ink, size, 510., false), align);
        self.canvas.vg.restore();
    }
    pub fn label(&mut self, r: Rect, value: &str) {
        self.text(r, value, self.theme.ink, 14., Align::Left)
    }
    pub fn card(&mut self, r: Rect) {
        self.fill(r, 16., self.theme.panel)
    }
    pub fn divider(&mut self, r: Rect) {
        self.fill(r, 0., self.theme.surface)
    }
    pub fn badge(&mut self, r: Rect, label: &str, ink: Color) {
        self.fill(r, r.h * 0.5, Color { a: 0.13, ..ink });
        self.text(r, label, ink, 12., Align::Center)
    }
    pub fn tooltip(&mut self, r: Rect, text: &str) {
        if contains(r, self.state.pointer) {
            self.state.tooltip = Some(text.into())
        }
    }
    fn button_part(&mut self, key: Target, r: Rect, label: &str, selected: bool) -> bool {
        let hover = self.hot(key, r);
        let click = self.hit(key, r);
        let bg = if selected {
            self.theme.accent
        } else if hover {
            self.theme.hover
        } else {
            self.theme.surface
        };
        self.fill(
            if self.state.down == Some(key) {
                r.inset(1.)
            } else {
                r
            },
            8.,
            bg,
        );
        self.text(
            r,
            label,
            if selected {
                self.theme.dark
            } else {
                self.theme.ink
            },
            14.,
            Align::Center,
        );
        click
    }
    pub fn button(&mut self, id: u64, r: Rect, label: &str) -> bool {
        self.button_part((id, 0), r, label, false)
    }
    pub fn primary(&mut self, id: u64, r: Rect, label: &str) -> bool {
        self.button_part((id, 0), r, label, true)
    }
    pub fn icon_button(&mut self, id: u64, r: Rect, glyph: &str, tooltip: &str) -> bool {
        self.tooltip(r, tooltip);
        self.button(id, r, glyph)
    }
    pub fn checkbox(&mut self, id: u64, r: Rect, label: &str, value: &mut bool) -> bool {
        let changed = self.hit((id, 0), r);
        if changed {
            *value = !*value
        }
        let (x, y) = (r.x + 9., r.center().1);
        self.fill(
            Rect::new(x - 9., y - 9., 18., 18.),
            5.,
            if *value {
                self.theme.accent
            } else if self.hot((id, 0), r) {
                self.theme.hover
            } else {
                self.theme.surface
            },
        );
        if *value {
            let mut path = Path::new();
            path.move_to(x - 5., y);
            path.line_to(x - 1., y + 4.);
            path.line_to(x + 5., y - 4.);
            let mut ink = Paint::color(self.theme.dark);
            ink.set_line_width(2.);
            self.canvas.vg.stroke_path(&path, &ink);
        }
        self.label(Rect::new(r.x + 28., r.y, r.w - 28., r.h), label);
        changed
    }
    pub fn radio(
        &mut self,
        id: u64,
        r: Rect,
        label: &str,
        index: usize,
        value: &mut usize,
    ) -> bool {
        let clicked = self.hit((id, 0), r);
        if clicked {
            *value = index
        }
        let (x, y) = (r.x + 9., r.center().1);
        let active = *value == index;
        self.canvas.dot(
            x,
            y,
            9.,
            if active || self.hot((id, 0), r) {
                self.theme.accent
            } else {
                self.theme.hover
            },
        );
        self.canvas.dot(x, y, 7., self.theme.panel);
        if active {
            self.canvas.dot(x, y, 4., self.theme.accent)
        }
        self.label(Rect::new(r.x + 28., r.y, r.w - 28., r.h), label);
        clicked
    }
    pub fn switch(&mut self, id: u64, r: Rect, value: &mut bool) -> bool {
        let clicked = self.hit((id, 0), r);
        if clicked {
            *value = !*value
        }
        self.fill(
            r,
            r.h / 2.,
            if *value {
                self.theme.accent
            } else if self.hot((id, 0), r) {
                self.theme.hover
            } else {
                self.theme.surface
            },
        );
        self.canvas.dot(
            r.x + if *value { r.w - r.h / 2. } else { r.h / 2. },
            r.center().1,
            r.h / 2. - 3.,
            if *value {
                self.theme.dark
            } else {
                self.theme.ink
            },
        );
        clicked
    }
    pub fn progress(&mut self, r: Rect, value: f32) {
        self.fill(r, r.h / 2., self.theme.surface);
        if value > 0. {
            self.fill(
                Rect {
                    w: r.w * value.min(1.),
                    ..r
                },
                r.h / 2.,
                self.theme.accent,
            )
        }
    }
    pub fn spinner(&mut self, r: Rect, seconds: f32) {
        let (x, y) = r.center();
        let size = r.w.min(r.h);
        for i in 0..10 {
            let a = (seconds + i as f32 * 0.1) * std::f32::consts::TAU;
            self.canvas.dot(
                x + a.cos() * size * 0.38,
                y + a.sin() * size * 0.38,
                size * 0.069,
                Color {
                    a: 0.1 + i as f32 * 0.1,
                    ..self.theme.accent
                },
            );
        }
    }
    pub fn slider(&mut self, id: u64, r: Rect, value: &mut f32) -> bool {
        let old = *value;
        self.hit((id, 0), r);
        if self.state.drag == Some((id, 0)) {
            *value = ((self.state.pointer.0 - r.x - 6.) / (r.w - 12.).max(1.)).clamp(0., 1.)
        }
        *value = (*value + self.step(id) as f32 * 0.01).clamp(0., 1.);
        let y = r.center().1;
        self.progress(Rect::new(r.x + 6., y - 2., r.w - 12., 4.), *value);
        self.canvas.dot(
            r.x + 6. + *value * (r.w - 12.),
            y,
            if self.hot((id, 0), r) { 7. } else { 6. },
            self.theme.ink,
        );
        *value != old
    }
    pub fn number(
        &mut self,
        id: u64,
        r: Rect,
        value: &mut i32,
        range: std::ops::RangeInclusive<i32>,
    ) -> bool {
        let old = *value;
        let down = self.button_part((id, 0), Rect { w: r.h, ..r }, "−", false);
        let up = self.button_part(
            (id, 1),
            Rect {
                x: r.x + r.w - r.h,
                w: r.h,
                ..r
            },
            "+",
            false,
        );
        *value = value
            .saturating_add(self.step(id) + i32::from(up) - i32::from(down))
            .clamp(*range.start(), *range.end());
        self.text(
            Rect {
                x: r.x + r.h,
                w: r.w - 2. * r.h,
                ..r
            },
            &value.to_string(),
            self.theme.ink,
            15.,
            Align::Center,
        );
        *value != old
    }
    pub fn tabs(&mut self, id: u64, r: Rect, items: &[&str], value: &mut usize) -> bool {
        if items.is_empty() {
            return false;
        }
        let old = *value;
        if let Some((key, index)) = self.state.click
            && key == id
        {
            *value = index
        }
        *value = value
            .saturating_add_signed(self.step(id) as isize)
            .min(items.len() - 1);
        let w = (r.w + 4.) / items.len() as f32;
        for (i, label) in items.iter().enumerate() {
            self.button_part(
                (id, i),
                Rect {
                    x: r.x + w * i as f32,
                    w: w - 4.,
                    ..r
                },
                label,
                *value == i,
            );
        }
        old != *value
    }
    pub fn dropdown(&mut self, id: u64, r: Rect, items: &[&str], value: &mut usize) -> bool {
        if items.is_empty() {
            return false;
        }
        let old = *value;
        if self.hit((id, 0), r) {
            self.state.popup = if self.state.popup == Some(id) {
                None
            } else {
                self.state.highlight = *value;
                Some(id)
            };
        }
        if let Some((key, index)) = self.state.click
            && key == id
            && index > 0
        {
            if index <= items.len() {
                *value = index - 1;
            }
            self.state.popup = None;
            self.state.focus = Some((id, 0));
        }
        *value = value
            .saturating_add_signed(self.step(id) as isize)
            .min(items.len() - 1);
        let open = self.state.popup == Some(id);
        self.fill(
            r,
            9.,
            if open || self.hot((id, 0), r) {
                self.theme.hover
            } else {
                self.theme.surface
            },
        );
        self.label(
            Rect {
                x: r.x + 12.,
                w: r.w - 40.,
                ..r
            },
            items[*value],
        );
        let (x, y) = (r.x + r.w - 18., r.center().1);
        let mut p = Path::new();
        p.move_to(x - 5., y - 2.);
        p.line_to(x, y + 3.);
        p.line_to(x + 5., y - 2.);
        let mut ink = Paint::color(self.theme.ink);
        ink.set_line_width(1.6);
        self.canvas.vg.stroke_path(&p, &ink);
        if open {
            let space = (r.y - self.area.y).max(self.area.y + self.area.h - r.y - r.h);
            let count = (((space - 12.) / 34.).floor() as usize)
                .clamp(1, 10)
                .min(items.len());
            self.state.highlight = self.state.highlight.min(items.len() - 1);
            self.state.menu_len = items.len();
            self.state.page = count;
            let first = self
                .state
                .highlight
                .saturating_sub(count / 2)
                .min(items.len() - count);
            self.state.menu = Some(Menu {
                id,
                anchor: r,
                first,
                items: items[first..first + count]
                    .iter()
                    .map(|s| s.to_string())
                    .collect(),
                current: *value,
            });
        }
        old != *value
    }
    pub fn accordion(&mut self, id: u64, r: Rect, label: &str, open: &mut bool) -> bool {
        let clicked = self.hit((id, 0), r);
        if clicked {
            *open = !*open
        }
        self.text(
            r,
            if *open { "−" } else { "+" },
            self.theme.accent,
            19.,
            Align::Right,
        );
        self.label(Rect { w: r.w - 24., ..r }, label);
        clicked
    }
    /// Position a drawer over the content. Earlier controls become inert until closed.
    pub fn modal(&mut self, r: Rect) {
        self.state.hits.clear();
        self.state.menu = None;
        self.state.popup = None;
        self.fill(self.area, 0., Color::rgba(5, 5, 11, 185));
        self.card(r);
    }
    pub fn toast(&mut self, r: Rect, message: &str) {
        self.fill(r, 10., self.theme.accent);
        self.text(r, message, self.theme.dark, 14., Align::Center);
    }
    fn overlays(&mut self) {
        if let Some(r) = self.state.dock_preview.take() {
            self.fill(
                r,
                5.,
                Color {
                    a: 0.32,
                    ..self.theme.accent
                },
            );
        }
        if let Some(menu) = self.state.menu.take() {
            let h = menu.items.len() as f32 * 34. + 8.;
            let a = menu.anchor;
            let y = if a.y + a.h + h + 4. > self.area.y + self.area.h {
                a.y - h - 4.
            } else {
                a.y + a.h + 4.
            };
            let y = y.clamp(
                self.area.y,
                (self.area.y + self.area.h - h).max(self.area.y),
            );
            let rect = Rect::new(a.x, y, a.w, h);
            self.fill(rect, 10., Color::hex("48465e"));
            self.fill(rect.inset(1.), 9., self.theme.panel);
            for (i, label) in menu.items.iter().enumerate() {
                let r = Rect::new(a.x + 4., y + 4. + i as f32 * 34., a.w - 8., 34.);
                let index = menu.first + i;
                let id = (menu.id, index + 1);
                self.hit(id, r);
                if index == self.state.highlight || self.hot(id, r) {
                    self.fill(r, 6., self.theme.hover)
                }
                self.text(
                    Rect {
                        x: r.x + 10.,
                        w: r.w - 20.,
                        ..r
                    },
                    label,
                    if index == menu.current {
                        self.theme.accent
                    } else {
                        self.theme.ink
                    },
                    14.,
                    Align::Left,
                );
            }
        } else {
            self.state.popup = None;
            if let Some(tip) = self.state.tooltip.take() {
                let (x, y) = self.state.pointer;
                let w = (tip.len() as f32 * 7. + 22.).min(self.area.w);
                let b = Rect::new(
                    (x - w * 0.5).clamp(self.area.x, self.area.x + self.area.w - w),
                    if y < self.area.y + 46. {
                        y + 24.
                    } else {
                        y - 40.
                    },
                    w,
                    30.,
                );
                self.fill(b, 6., self.theme.ink);
                self.text(b, &tip, self.theme.dark, 12., Align::Center);
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn accessible_targets_obey_modal_and_keyboard_order() {
        let mut w = Widgets::default();
        assert!(!w.key(NamedKey::Tab, false, false));
        for key in [(1, 0), (2, 0), (2, 1), (2, 2)] {
            w.hits.push(Hit {
                key,
                bounds: Rect::new(0., 0., 20., 20.),
            });
        }
        w.popup = Some(2);
        w.menu_len = 2;
        assert_eq!(w.targets().count(), 3);
        assert!(!w.focus_target(1, 0, true));
        assert!(w.focus_target(2, 2, false));
        assert_eq!(w.highlight, 1);
        assert!(w.key(NamedKey::Enter, false, false));
        assert_eq!(w.click, Some((2, 2)));
        assert!(w.key(NamedKey::Escape, false, false));
        assert!(!w.focus_target(2, 2, true));
        assert!(w.focus_target(1, 0, true));
        assert_eq!(w.click, Some((1, 0)));
    }
    #[test]
    fn routing_respects_topmost_hit_release_bounds_and_keyboard_order() {
        let mut w = Widgets::default();
        for id in [1, 2] {
            w.hits.push(Hit {
                key: (id, 0),
                bounds: Rect::new(0., 0., 40., 40.),
            })
        }
        assert!(w.pointer(10., 10., Pointer::Down));
        assert_eq!(w.focused(), Some(2));
        w.pointer(60., 10., Pointer::Up);
        assert_eq!(w.click, None);
        w.pointer(10., 10., Pointer::Down);
        w.pointer(12., 12., Pointer::Up);
        assert_eq!(w.click, Some((2, 0)));
        w.next_focus();
        assert_eq!(w.focused(), Some(1));
        w.shift = true;
        w.next_focus();
        assert_eq!(w.focused(), Some(2));
    }
}

mod composite;
pub use composite::{DataGrid, Date, Dock, Entry, FileExplorer};

pub mod data;
pub mod graph;

mod docking;
pub use docking::{DockDrag, DockLayout, DockWindows, Placement};

#[test]
#[ignore = "requires a GPU"]
fn large_menu_navigation_is_bounded_and_cancelable() {
    use canto_gpu::Gpu;
    use canto_paint::viewport;
    let (g, _) = Gpu::new(&wgpu::Instance::default(), None);
    let mut c = Canvas::new(&g);
    let target = viewport(&g, &mut c, "menu", 240, 240).unwrap();
    let mut w = Widgets::default();
    let mut selected = 0;
    let items = vec!["item"; 10000];
    let mut draw = |w: &mut Widgets, value: &mut usize| {
        c.frame(&g, &target, 1., |c, area| {
            w.draw(c, area, |p| {
                p.dropdown(7, Rect::new(8., 8., 180., 32.), &items, value);
            })
        })
    };
    draw(&mut w, &mut selected);
    for key in [NamedKey::Tab, NamedKey::Enter] {
        w.key(key, false, false);
    }
    draw(&mut w, &mut selected);
    assert!(w.hits.len() <= 7 && w.is_open());
    w.key(NamedKey::End, false, false);
    draw(&mut w, &mut selected);
    assert_eq!(w.hits.last().unwrap().key, (7, 10000));
    w.key(NamedKey::Escape, false, false);
    assert_eq!(selected, 0);
    assert_eq!(w.focused(), Some(7));
    w.key(NamedKey::Enter, false, false);
    draw(&mut w, &mut selected);
    w.key(NamedKey::End, false, false);
    w.key(NamedKey::Enter, false, false);
    draw(&mut w, &mut selected);
    assert_eq!(selected, 9999);
    assert!(!w.is_open());
}

mod properties;
pub use properties::{Field, Property, PropertyValue};
mod curve;
pub use curve::{CurveEditor, TrackEditor};
mod gradient;
pub use gradient::GradientEditor;
mod commands;
pub use commands::Commands;

#[cfg(all(
    feature = "terminal",
    not(any(target_arch = "wasm32", target_os = "android", target_os = "ios"))
))]
mod terminal;
pub use canto_behavior as behavior;
pub use canto_commands::Shortcuts;
