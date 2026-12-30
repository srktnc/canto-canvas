//! An opt-in PTY for local desktop hosts. No shell is spawned on import.
//! Launch only trusted programs chosen by the user. Never feed UI source to it.
use crate::{
    paint::{Align, Color, Rect},
    widgets::Panel,
};
pub use canto_terminal::Terminal;
pub use canto_terminal::{Screen, TerminalColor, TerminalSelection};
fn ink(value: TerminalColor, default: Color) -> Color {
    match value {
        TerminalColor::Default => default,
        TerminalColor::Rgb(r, g, b) => Color::rgb(r, g, b),
        TerminalColor::Idx(i @ 0..=15) => Color::hex(
            [
                "11111b", "ef5350", "66bb6a", "ffca28", "42a5f5", "ab47bc", "26c6da", "bdbdbd",
                "757575", "ff8a80", "b9f6ca", "fff59d", "82b1ff", "ea80fc", "84ffff", "ffffff",
            ][i as usize],
        ),
        TerminalColor::Idx(i @ 16..=231) => {
            let n = i - 16;
            let channel = |v: u8| if v == 0 { 0 } else { 55 + 40 * v };
            Color::rgb(channel(n / 36), channel(n / 6 % 6), channel(n % 6))
        }
        TerminalColor::Idx(i) => {
            let v = 8 + 10 * (i - 232);
            Color::rgb(v, v, v)
        }
    }
}
impl Panel<'_> {
    /// Paint the visible VT screen. Polling, input, resizing and clipboard
    /// writes remain explicit host operations.
    pub fn terminal(&mut self, r: Rect, screen: &Screen, selection: Option<TerminalSelection>) {
        if r.w <= 0. || r.h <= 0. {
            return;
        }
        let (rows, cols) = screen.size();
        let (w, h) = (r.w / f32::from(cols.get()), r.h / f32::from(rows.get()));
        let selection = selection.filter(|s| s.offset == screen.scrollback());
        self.fill(r, 0., self.theme.dark);
        for row in 0..rows.get() {
            for col in 0..cols.get() {
                let Some(cell) = screen.cell(row, col) else {
                    continue;
                };
                if cell.is_wide_continuation() {
                    continue;
                }
                let b = Rect::new(
                    r.x + w * f32::from(col),
                    r.y + h * f32::from(row),
                    if cell.is_wide() { 2. * w } else { w },
                    h,
                );
                let (mut fg, mut bg) = (
                    ink(cell.fgcolor(), self.theme.ink),
                    ink(cell.bgcolor(), self.theme.dark),
                );
                if cell.inverse() {
                    std::mem::swap(&mut fg, &mut bg);
                }
                if selection.is_some_and(|s| s.contains(row, col)) {
                    bg = self.theme.accent;
                    fg = self.theme.dark;
                }
                if bg != self.theme.dark {
                    self.fill(b, 0., bg);
                }
                if cell.has_contents() {
                    self.text(
                        b,
                        cell.contents(),
                        fg,
                        (h * 0.78).min(w * 1.6),
                        Align::Center,
                    );
                }
                if cell.underline()
                    || (!screen.hide_cursor()
                        && screen.scrollback() == 0
                        && screen.cursor_position() == (row, col))
                {
                    self.fill(
                        Rect::new(b.x, b.y + (h - 2.).max(0.), b.w, h.min(2.)),
                        0.,
                        fg,
                    );
                }
            }
        }
    }
}
