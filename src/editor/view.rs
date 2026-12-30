use super::Document;
use crate::{
    paint::*,
    typography::{LineMap, MixedLine},
};
#[cfg(not(any(target_arch = "wasm32", target_os = "ios", target_os = "android")))]
use arboard::Clipboard;
use std::ops::Range;
use unicode_segmentation::UnicodeSegmentation;
use winit::{
    dpi::{LogicalPosition, LogicalSize},
    event::{Ime, MouseButton, MouseScrollDelta, WindowEvent},
    keyboard::{Key, ModifiersState, NamedKey},
    window::Window,
};

mod rows;
const LEADING: f32 = 24.;
const PADDING: f32 = 12.;

/// Foreground run in UTF-8 byte offsets relative to one line.
#[derive(Clone, PartialEq)]
pub struct Span {
    pub range: Range<usize>,
    pub ink: Color,
    pub underline: bool,
}

/// Style a single visible line. Implementations can use the row number to
/// retrieve pre-tokenized spans, without touching the rest of the document.
pub type Highlighter = fn(usize, &str) -> Vec<Span>;

/// Lightweight Rust token colors for tool previews. No cross-line lexer state.
pub fn rust_syntax(_row: usize, line: &str) -> Vec<Span> {
    let mut spans = vec![];
    let mut parts = line.split_word_bound_indices().peekable();
    while let Some((start, token)) = parts.next() {
        let mut end = start + token.len();
        let ink = match token {
            "/" if line[start..].starts_with("//") => {
                spans.push(Span {
                    range: start..line.len(),
                    ink: Color::hex("8187a5"),
                    underline: false,
                });
                break;
            }
            "\"" => {
                for (i, part) in parts.by_ref() {
                    end = i + part.len();
                    if part == "\"" && !line[..i].ends_with('\\') {
                        break;
                    }
                }
                "9bdfb8"
            }
            "fn" | "let" | "impl" | "struct" | "match" | "return" | "for" | "if" | "else"
            | "pub" | "enum" | "use" | "in" | "mod" | "as" | "mut" | "self" | "true" | "false" => {
                "c4a4ff"
            }
            _ if token.starts_with(char::is_numeric) => "ffbd8c",
            _ if token.starts_with(char::is_uppercase) => "8bdafa",
            _ if token.starts_with(char::is_alphabetic)
                && parts.peek().is_some_and(|(_, v)| *v == "(" || *v == "!") =>
            {
                "f0cf87"
            }
            _ => continue,
        };
        spans.push(Span {
            range: start..end,
            ink: Color::hex(ink),
            underline: false,
        });
    }
    spans
}

#[derive(Default)]
struct Preedit {
    text: String,
    cursor: Option<(usize, usize)>,
}
impl Preedit {
    fn update(&mut self, text: &str, cursor: Option<(usize, usize)>) {
        text.clone_into(&mut self.text);
        let snap = |index| {
            text.grapheme_indices(true)
                .map(|(offset, _)| offset)
                .find(|&offset| offset >= index)
                .unwrap_or(text.len())
        };
        self.cursor = cursor.map(|(a, b)| (snap(a), snap(b)));
    }
}

/// A controlled, native input surface. Call `event` on window events, then
/// `draw` in your Canvas frame. Text and selection live in `document`.
pub struct Editor {
    pub document: Document,
    pub highlight: Option<Highlighter>,
    pub line_numbers: bool,
    pub placeholder: String,
    pub font: Option<femtovg::FontId>,
    /// Ordered canvas-local faces after the primary font. The first eight
    /// distinct faces, including built-in fallbacks, participate in shaping.
    pub fallback_fonts: Vec<femtovg::FontId>,
    /// OpenType variation axes applied to measurement, painting and preedit.
    pub font_variations: Vec<([u8; 4], f32)>,
    pub clipboard_error: Option<String>,
    #[cfg(not(any(target_arch = "wasm32", target_os = "ios", target_os = "android")))]
    clip: Option<Clipboard>,
    bounds: Rect,
    pointer: (f32, f32),
    scroll: (f32, f32),
    mods: ModifiersState,
    focus: bool,
    dragging: bool,
    reveal: bool,
    preedit: Preedit,
    caret_rect: Rect,
    folds: Vec<Range<usize>>,
    fold_revision: u64,
    rows: rows::Rows,
    painted_rows: usize,
}
impl Editor {
    fn handle_ime(&mut self, ime: &Ime) {
        match ime {
            Ime::Preedit(text, cursor) => self.preedit.update(text, *cursor),
            Ime::Commit(text) => {
                self.preedit = Preedit::default();
                self.document.insert(text)
            }
            Ime::Disabled => self.preedit = Preedit::default(),
            Ime::Enabled => (),
        }
    }

    pub fn new(text: &str, multiline: bool) -> Self {
        Self {
            document: Document::new(text, multiline),
            highlight: None,
            line_numbers: false,
            placeholder: String::new(),
            font: None,
            fallback_fonts: Vec::new(),
            font_variations: Vec::new(),
            clipboard_error: None,
            #[cfg(not(any(target_arch = "wasm32", target_os = "ios", target_os = "android")))]
            clip: None,
            bounds: Rect::default(),
            pointer: (-1., -1.),
            scroll: (0., 0.),
            mods: ModifiersState::empty(),
            focus: false,
            dragging: false,
            reveal: true,
            preedit: Preedit::default(),
            caret_rect: Rect::default(),
            folds: vec![],
            fold_revision: 0,
            rows: Default::default(),
            painted_rows: 0,
        }
    }
    /// Scroll to a logical vertical offset, clamped on the next draw.
    pub fn scroll_to_y(&mut self, offset: f32) {
        if offset.is_finite() {
            self.scroll.1 = offset.max(0.);
            self.reveal = false;
        }
    }
    /// Keep the first line and collapse the remaining rows. Editing reopens
    /// folded ranges so a stale source range cannot conceal newly inserted text.
    pub fn toggle_fold(&mut self, range: Range<usize>) -> bool {
        self.refresh_folds();
        if range.len() < 2 || range.end > self.document.line_count() {
            return false;
        }
        if let Some(i) = self.folds.iter().position(|r| *r == range) {
            self.folds.remove(i);
            return false;
        }
        self.folds
            .retain(|r| r.end <= range.start || r.start >= range.end);
        if range.contains(&self.document.row()) {
            self.document
                .move_to(self.document.line_range(range.start).start, false);
        }
        self.folds.push(range);
        self.folds.sort_by_key(|r| r.start);
        true
    }
    pub fn is_folded(&self, row: usize) -> bool {
        self.folds.iter().any(|r| r.start == row)
    }
    pub fn reveal_caret(&mut self) {
        self.folds
            .retain(|r| self.document.row() <= r.start || self.document.row() >= r.end);
        self.reveal = true;
    }
    fn refresh_folds(&mut self) {
        if self.fold_revision != self.document.revision()
            || self
                .folds
                .last()
                .is_some_and(|r| r.end > self.document.line_count())
        {
            self.folds.clear();
            self.fold_revision = self.document.revision();
        }
    }
    fn source_row(&self, mut visual: usize) -> usize {
        for r in &self.folds {
            if visual > r.start {
                visual += r.len() - 1
            }
        }
        visual.min(self.document.line_count() - 1)
    }
    fn visual_row(&self, row: usize) -> usize {
        row - self
            .folds
            .iter()
            .map(|r| row.min(r.end).saturating_sub(r.start + 1))
            .sum::<usize>()
    }
    fn move_lines(&mut self, delta: isize, extend: bool) {
        let row = self.document.row();
        let target = self.source_row(self.visual_row(row).saturating_add_signed(delta));
        self.document
            .move_vertical(target as isize - row as isize, extend)
    }
    pub fn focused(&self) -> bool {
        self.focus
    }
    pub fn focus(&mut self, window: &Window, enabled: bool) {
        self.focus = enabled;
        self.dragging = false;
        self.preedit = Preedit::default();
        self.reveal = true;
        window.set_ime_allowed(enabled);
    }
    fn content(&self) -> Rect {
        let mut r = self.bounds;
        let gutter = if self.line_numbers { 58. } else { PADDING };
        r.x += gutter;
        r.w = (r.w - gutter - PADDING).max(1.);
        if self.document.is_multiline() {
            r.y += PADDING;
            r.h = (r.h - 2. * PADDING).max(1.);
        } else {
            r.y += (r.h - LEADING) * 0.5;
            r.h = LEADING
        }
        r
    }
    fn contains(&self) -> bool {
        let r = self.bounds;
        self.pointer.0 >= r.x
            && self.pointer.0 < r.x + r.w
            && self.pointer.1 >= r.y
            && self.pointer.1 < r.y + r.h
    }
    fn paint(&self, c: &Canvas) -> Paint {
        let mut p = c.font(Color::hex("eeeffa"), 15., 460., false);
        let primary = self.font.unwrap_or(c.sans);
        let mut faces = [primary; 8];
        let mut count = 1;
        for id in self.fallback_fonts.iter().copied().chain([c.sans, c.serif]) {
            if !faces[..count].contains(&id) {
                faces[count] = id;
                count += 1;
                if count == faces.len() {
                    break;
                }
            }
        }
        p.set_font(&faces[..count]);
        for (tag, value) in &self.font_variations {
            if value.is_finite() {
                p.set_font_variation(tag, *value);
            }
        }
        p
    }
    fn mixed(c: &Canvas, text: &str, p: &Paint) -> Option<MixedLine> {
        MixedLine::new(text, p, |part| c.vg.measure_text(0., 0., part, p).ok())
    }
    fn caret_map(&self, c: &Canvas, text: &str, p: &Paint) -> LineMap {
        Self::line_map(c, text, p, Self::mixed(c, text, p).as_ref())
    }
    fn line_map(c: &Canvas, text: &str, p: &Paint, mixed: Option<&MixedLine>) -> LineMap {
        if let Some(mixed) = mixed {
            return mixed.map(text);
        }
        c.vg.measure_text(0., 0., text, p)
            .map(|m| LineMap::new(text, &m))
            .unwrap_or_default()
    }
    fn place(&mut self, c: &Canvas, extend: bool) {
        let r = self.content();
        let row =
            self.source_row(((self.pointer.1 - r.y + self.scroll.1) / LEADING).floor() as usize);
        let line = self.document.line(row);
        let map = self.caret_map(c, line, &self.paint(c));
        let pos =
            self.document.line_range(row).start + map.hit(self.pointer.0 - r.x + self.scroll.0);
        if self.mods.alt_key() && !extend {
            self.document.add_selection(pos..pos);
        } else {
            self.document.move_to(pos, extend);
        }
        self.reveal = true;
    }
    #[cfg(not(any(target_arch = "wasm32", target_os = "ios", target_os = "android")))]
    fn clipboard(&mut self, op: char) -> Result<(), arboard::Error> {
        if self.clip.is_none() {
            self.clip = Some(Clipboard::new()?)
        }
        let clip = self.clip.as_mut().unwrap();
        match op {
            'v' => self.document.paste(&clip.get_text()?),
            'x' | 'c' if self.document.selections().any(|s| !s.is_empty()) => {
                let mut ranges = self
                    .document
                    .selections()
                    .filter(|s| !s.is_empty())
                    .collect::<Vec<_>>();
                ranges.sort_unstable_by_key(|s| s.start);
                let text = ranges
                    .into_iter()
                    .map(|r| &self.document.text()[r])
                    .collect::<Vec<_>>()
                    .join("\n");
                clip.set_text(text)?;
                if op == 'x' {
                    self.document.insert("")
                }
            }
            _ => (),
        }
        Ok(())
    }
    #[cfg(any(target_arch = "wasm32", target_os = "ios", target_os = "android"))]
    fn clipboard(&mut self, _op: char) -> Result<(), String> {
        Err("Clipboard requires a host adapter on this platform".into())
    }
    fn key(&mut self, key: Key<&str>, text: Option<&str>) -> bool {
        let command = if cfg!(target_os = "macos") {
            self.mods.super_key()
        } else {
            self.mods.control_key()
        };
        let word = if cfg!(target_os = "macos") {
            self.mods.alt_key() && !command
        } else {
            self.mods.control_key()
        };
        let shift = self.mods.shift_key();
        if command && let Key::Character(s) = key {
            match s.to_ascii_lowercase().as_str() {
                "a" => self.document.select_all(),
                "b" if self.document.is_multiline() => {
                    self.document.toggle_markup("**");
                }
                "i" if self.document.is_multiline() => {
                    self.document.toggle_markup("_");
                }
                "d" => {
                    self.document.add_next();
                }
                "z" if shift => self.document.redo(),
                "z" => self.document.undo(),
                "y" => self.document.redo(),
                "x" | "c" | "v" => {
                    self.clipboard_error = self
                        .clipboard(s.chars().next().unwrap().to_ascii_lowercase())
                        .err()
                        .map(|e| e.to_string())
                }
                _ => return false,
            }
            return true;
        }
        let page = ((self.bounds.h / LEADING) as isize).max(1);
        match key {
            Key::Named(NamedKey::ArrowUp) => {
                self.move_lines(-1, shift);
                return true;
            }
            Key::Named(NamedKey::ArrowDown) => {
                self.move_lines(1, shift);
                return true;
            }
            Key::Named(NamedKey::PageUp) => {
                self.move_lines(-page, shift);
                return true;
            }
            Key::Named(NamedKey::PageDown) => {
                self.move_lines(page, shift);
                return true;
            }
            _ => (),
        }
        let d = &mut self.document;
        match key {
            Key::Named(NamedKey::Backspace) => d.delete(false),
            Key::Named(NamedKey::Delete) => d.delete(true),
            Key::Named(NamedKey::ArrowLeft) if word => d.move_word(false, shift),
            Key::Named(NamedKey::ArrowRight) if word => d.move_word(true, shift),
            Key::Named(NamedKey::ArrowLeft) if command => {
                d.move_to(d.line_range(d.row()).start, shift)
            }
            Key::Named(NamedKey::ArrowRight) if command => {
                d.move_to(d.line_range(d.row()).end, shift)
            }
            Key::Named(NamedKey::ArrowLeft) => d.move_horizontal(false, shift),
            Key::Named(NamedKey::ArrowRight) => d.move_horizontal(true, shift),
            Key::Named(NamedKey::Home) => d.move_to(
                if command {
                    0
                } else {
                    d.line_range(d.row()).start
                },
                shift,
            ),
            Key::Named(NamedKey::End) => d.move_to(
                if command {
                    d.len_bytes()
                } else {
                    d.line_range(d.row()).end
                },
                shift,
            ),
            Key::Named(NamedKey::Enter) if d.is_multiline() => d.insert("\n"),
            Key::Named(NamedKey::Tab)
                if d.is_multiline()
                    && d.caret_count() == 1
                    && (shift || !d.selection().is_empty()) =>
            {
                d.indent_lines(shift);
            }
            Key::Named(NamedKey::Tab) if d.is_multiline() => d.insert("    "),
            _ => {
                if command {
                    return false;
                }
                let Some(s) = text.filter(|t| !t.is_empty() && !t.chars().any(char::is_control))
                else {
                    return false;
                };
                d.insert(s);
            }
        }
        true
    }
    /// Return true if this event was consumed. Forward IME events exactly once.
    pub fn event(&mut self, c: &Canvas, w: &Window, e: &WindowEvent) -> bool {
        match e {
            WindowEvent::ModifiersChanged(mods) => {
                self.mods = mods.state();
                return false;
            }
            WindowEvent::CursorMoved { position, .. } => {
                let p = position.to_logical::<f32>(w.scale_factor());
                self.pointer = (p.x, p.y);
                if !self.dragging {
                    return false;
                }
                self.place(c, true)
            }
            WindowEvent::MouseInput {
                button: MouseButton::Left,
                state,
                ..
            } => {
                if state.is_pressed() {
                    if !self.contains() {
                        if self.focus {
                            self.focus(w, false);
                            w.request_redraw()
                        }
                        return false;
                    }
                    self.focus(w, true);
                    self.dragging = !self.mods.alt_key();
                    self.place(c, self.mods.shift_key());
                } else if self.dragging {
                    self.dragging = false
                } else {
                    return false;
                }
            }
            WindowEvent::Focused(false) => {
                self.dragging = false;
                self.mods = ModifiersState::empty();
                self.preedit = Preedit::default();
                return false;
            }
            WindowEvent::MouseWheel { delta, .. }
                if self.contains() && self.document.is_multiline() =>
            {
                let delta = match delta {
                    MouseScrollDelta::PixelDelta(d) => d.to_logical::<f32>(w.scale_factor()).y,
                    MouseScrollDelta::LineDelta(_, d) => d * LEADING * 2.,
                };
                self.scroll.1 -= delta;
            }
            WindowEvent::Ime(ime) if self.focus => {
                self.handle_ime(ime);
                self.reveal = true;
            }
            WindowEvent::KeyboardInput { event, .. } if self.focus && event.state.is_pressed() => {
                if event.logical_key == Key::Named(NamedKey::Escape) {
                    if self.document.caret_count() > 1 {
                        self.document.clear_secondary()
                    } else {
                        self.focus(w, false)
                    }
                } else if self.preedit.text.is_empty()
                    && !self.key(event.logical_key.as_ref(), event.text.as_deref())
                {
                    return false;
                }
                self.reveal = true;
            }
            _ => return false,
        }
        w.request_redraw();
        true
    }
    /// Keep the native candidate popup near the visual insertion point.
    pub fn synchronize_ime(&self, w: &Window) {
        if self.focus {
            let r = self.caret_rect;
            w.set_ime_cursor_area(LogicalPosition::new(r.x, r.y), LogicalSize::new(r.w, r.h))
        }
    }
    /// Number of visible source rows rasterized in the last draw.
    pub fn painted_rows(&self) -> usize {
        self.painted_rows
    }
    pub fn draw(&mut self, c: &mut Canvas, bounds: Rect) {
        let highlight = self.highlight;
        self.draw_styled(c, bounds, |row, line| {
            highlight.map(|f| f(row, line)).unwrap_or_default()
        });
    }
    /// Draw with a host-provided style callback scoped to visible source lines.
    pub fn draw_styled(
        &mut self,
        c: &mut Canvas,
        bounds: Rect,
        style: impl FnMut(usize, &str) -> Vec<Span>,
    ) {
        self.refresh_folds();
        if self.reveal {
            self.reveal_caret()
        }
        self.bounds = bounds;
        let r = self.content();
        let document = &self.document;
        let paint = self.paint(c);
        let row = document.row();
        let caret_y = self.visual_row(row) as f32 * LEADING;
        let active = document.line(row);
        let mut active_mixed = Self::mixed(c, active, &paint);
        let mut active_map = Self::line_map(c, active, &paint, active_mixed.as_ref());
        let caret_x = active_map.caret(document.caret() - document.line_range(row).start);
        if self.reveal {
            self.scroll.0 = self.scroll.0.min(caret_x).max(caret_x + 2. - r.w).max(0.);
            self.scroll.1 = self
                .scroll
                .1
                .min(caret_y)
                .max(caret_y + LEADING - r.h)
                .max(0.);
            self.reveal = false;
        }
        let display_count = self.visual_row(document.line_count());
        self.scroll.1 = self
            .scroll
            .1
            .clamp(0., (display_count as f32 * LEADING - r.h).max(0.));
        self.caret_rect = Rect::new(
            r.x + caret_x - self.scroll.0,
            r.y + caret_y - self.scroll.1 + 3.,
            1.5,
            LEADING - 6.,
        );
        c.rect(
            bounds,
            10.,
            &Paint::color(Color::hex(if self.focus { "ac91ff" } else { "39394b" })),
        );
        c.rect(bounds.inset(1.), 9., &Paint::color(Color::hex("111119")));
        let start = (self.scroll.1 / LEADING).floor() as usize;
        let end = (start + (r.h / LEADING).ceil() as usize + 1).min(display_count);
        let mut rows = std::mem::take(&mut self.rows);
        self.painted_rows = rows.draw(self, c, start..end, style, |c, marks| {
            let paint = self.paint(c);

            if document.len_bytes() == 0
                && !self.placeholder.is_empty()
                && self.preedit.text.is_empty()
            {
                c.vg.save();
                c.vg.intersect_scissor(r.x, r.y, r.w, r.h);
                c.text(
                    r,
                    &self.placeholder,
                    c.font(Color::hex("8d90aa"), 15., 450., false),
                    Align::Left,
                );
                c.vg.restore();
            }
            for visual in start..end {
                let i = self.source_row(visual);
                let Some((mark, shift)) = marks(i) else {
                    continue;
                };
                let text = document.line(i);
                let range = document.line_range(i);
                let y = r.y + LEADING * visual as f32 - self.scroll.1 + shift;
                if self.line_numbers && y + LEADING <= r.y + r.h && y >= r.y {
                    c.text(
                        Rect::new(self.bounds.x, y, 44., LEADING),
                        &(i + 1).to_string(),
                        c.font(Color::hex("8787a1"), 12., 440., false),
                        Align::Right,
                    );
                }
                c.vg.save();
                c.vg.intersect_scissor(r.x, r.y, r.w, r.h);
                let line = Rect::new(r.x - self.scroll.0, y, r.w + self.scroll.0, LEADING);
                if i == row && self.focus && self.line_numbers {
                    c.rect(line, 0., &Paint::color(Color::hex("ffffff0b")));
                }

                // A source row appears at most once, even when folds are active.
                // Share its shaped runs across caret placement, selections and paint.
                let mixed = if i == row {
                    active_mixed.take()
                } else {
                    Self::mixed(c, text, &paint)
                };
                let map = if i == row {
                    std::mem::take(&mut active_map)
                } else if !mark.is_empty()
                    || document.selections().any(|selection| {
                        if selection.is_empty() {
                            self.focus
                                && range.start <= selection.start
                                && selection.start <= range.end
                        } else {
                            range.end >= selection.start && range.start < selection.end
                        }
                    })
                {
                    Self::line_map(c, text, &paint, mixed.as_ref())
                } else {
                    LineMap::default()
                };
                for (index, selection) in document.selections().enumerate() {
                    if selection.is_empty() {
                        if self.focus
                            && index != 0
                            && selection.start >= range.start
                            && selection.start <= range.end
                        {
                            c.rect(
                                Rect::new(
                                    line.x + map.caret(selection.start - range.start),
                                    y + 3.,
                                    1.5,
                                    LEADING - 6.,
                                ),
                                0.,
                                &Paint::color(Color::hex("d6caff")),
                            );
                        }
                        continue;
                    }
                    if range.end < selection.start || range.start >= selection.end {
                        continue;
                    }
                    let start = selection.start.saturating_sub(range.start);
                    let stop = (selection.end - range.start).min(text.len());
                    for (x, width) in map.highlight(start..stop) {
                        c.rect(
                            Rect::new(line.x + x, y, width, LEADING),
                            2.,
                            &Paint::color(Color::hex("494578")),
                        );
                    }
                }
                let draw = |c: &mut Canvas, p: &Paint| {
                    if let Some(mixed) = &mixed {
                        mixed.draw(c, line, text, p, None);
                    } else {
                        c.text(line, text, p.clone(), Align::Left);
                    }
                };
                draw(c, &paint);
                if self.is_folded(i) {
                    c.text(
                        Rect::new(r.x + r.w - 60., y, 46., LEADING),
                        "•••",
                        c.font(Color::hex("baadff"), 12., 500., false),
                        Align::Right,
                    );
                }
                for span in mark {
                    let mut p = paint.clone();
                    p.set_color(span.ink);
                    for (offset, width) in map.highlight(span.range) {
                        let x = line.x + offset;
                        c.vg.save();
                        c.vg.intersect_scissor(x, y, width, LEADING);
                        draw(c, &p);
                        if span.underline {
                            c.rect(
                                Rect::new(x, y + LEADING - 3., width, 1.),
                                0.,
                                &Paint::color(span.ink),
                            );
                        }
                        c.vg.restore();
                    }
                }
                c.vg.restore();
            }
        });
        self.rows = rows;
        c.vg.save();
        c.vg.intersect_scissor(r.x, r.y, r.w, r.h);
        if self.focus {
            let mut caret = self.caret_rect;
            if !self.preedit.text.is_empty() {
                let s = &self.preedit.text;
                let mixed = Self::mixed(c, s, &paint);
                let width = mixed.as_ref().map_or_else(
                    || {
                        c.vg.measure_text(0., 0., s, &paint)
                            .map_or(0., |m| m.width())
                    },
                    |m| m.width,
                );
                let mut pre = Rect::new(caret.x, caret.y - 3., width + 4., LEADING);
                pre.x = pre.x.min(r.x + r.w - pre.w).max(r.x);
                c.rect(pre, 1., &Paint::color(Color::hex("2d2541")));
                if let Some((a, b)) = self.preedit.cursor {
                    let map = Self::line_map(c, s, &paint, mixed.as_ref());
                    caret.x = pre.x + map.caret(a);
                    for (x, width) in map.highlight(a.min(b)..a.max(b)) {
                        c.rect(
                            Rect::new(pre.x + x, pre.y, width, LEADING),
                            1.,
                            &Paint::color(Color::hex("604c9e")),
                        );
                    }
                }
                if let Some(mixed) = mixed {
                    mixed.draw(c, pre, s, &paint, None);
                } else {
                    c.text(pre, s, paint.clone(), Align::Left);
                }
                c.rect(
                    Rect::new(pre.x, pre.y + LEADING - 2., pre.w, 1.),
                    0.,
                    &Paint::color(Color::hex("bea9ff")),
                );
            }
            if self.preedit.text.is_empty() || self.preedit.cursor.is_some() {
                self.caret_rect = caret;
                c.rect(caret, 0., &Paint::color(Color::hex("d6caff")));
            }
        }
        c.vg.restore();
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn preedit_and_word_selection_preserve_extended_graphemes() {
        let mut composition = Preedit::default();
        let emoji = "👩🏽‍💻";
        composition.update(emoji, Some((2, 0)));
        assert_eq!(composition.cursor, Some((emoji.len(), 0)));
        composition.update("かな", Some((3, 99)));
        assert_eq!(composition.cursor, Some((3, 6)));
        composition.update("", None);
        assert!(composition.cursor.is_none());

        let mut d = Document::new(&format!("e\u{301}cole {emoji}  שלום"), true);
        d.move_word(true, true);
        assert_eq!(d.selected_text(), "e\u{301}cole");
        d.move_word(true, false);
        d.move_word(false, true);
        assert_eq!(d.selected_text(), emoji);
        d.move_to(d.len_bytes(), false);
        d.move_word(false, true);
        assert_eq!(d.selected_text(), "שלום");
    }
    #[test]
    fn composition_cancel_and_commit_across_keyboard_reopen() {
        let mut editor = Editor::new("", true);
        for (draft, committed) in [("かな", "仮名"), ("I", "İ"), ("👩🏽", "👩🏽‍💻")]
        {
            editor.handle_ime(&Ime::Enabled);
            editor.handle_ime(&Ime::Preedit(draft.into(), Some((0, draft.len()))));
            editor.handle_ime(&Ime::Disabled);
            assert!(editor.preedit.text.is_empty());
            let old = editor.document.text().to_owned();
            editor.handle_ime(&Ime::Enabled);
            editor.handle_ime(&Ime::Preedit(draft.into(), None));
            editor.handle_ime(&Ime::Commit(committed.into()));
            assert!(editor.preedit.text.is_empty());
            assert_eq!(editor.document.text(), format!("{old}{committed}"));
        }
        assert_eq!(editor.document.text(), "仮名İ👩🏽‍💻");
    }
    #[test]
    fn folds_skip_hidden_rows_and_clear_on_edit() {
        let mut e = Editor::new("a\nb\nc\nd\ne\nf\ng", true);
        assert!(e.toggle_fold(0..3));
        assert!(e.toggle_fold(4..6));
        assert_eq!(e.visual_row(7), 4);
        assert_eq!(e.source_row(3), 6);
        e.move_lines(1, false);
        assert_eq!(e.document.row(), 3);
        e.document.insert("β");
        e.refresh_folds();
        assert!(e.folds.is_empty());
    }
    #[test]
    fn keyboard_typing_navigation_and_highlighting() {
        let mut editor = Editor::new("", true);
        editor.key(Key::Character("x"), Some("αβ"));
        editor.key(Key::Named(NamedKey::ArrowLeft), None);
        editor.key(Key::Named(NamedKey::Enter), None);
        assert_eq!(editor.document.text(), "α\nβ");
        let s = "let x = 42; // note";
        let colors = rust_syntax(0, s);
        assert_eq!(
            colors
                .iter()
                .map(|c| &s[c.range.clone()])
                .collect::<Vec<_>>(),
            ["let", "42", "// note"]
        );
    }
}
