//! Shared metrics and wrapping for Taffy measurement and GPU text drawing.
use crate::{
    paint::{Align, Canvas, Color, Paint, Rect},
    style::Style,
};
use femtovg::{FontId, TextContext, TextDecoration};
use std::borrow::Cow;
use std::{
    collections::HashMap,
    ops::Range,
    sync::atomic::{AtomicU64, Ordering},
};
use unicode_segmentation::UnicodeSegmentation;

struct Face {
    key: u64,
    metric_id: FontId,
    bytes: Vec<u8>,
}

pub(crate) struct Fonts {
    ctx: TextContext,
    sans: FontId,
    serif: FontId,
    extra: HashMap<String, Face>,
}

impl Default for Fonts {
    fn default() -> Self {
        let ctx = TextContext::default();
        let sans = ctx
            .add_font_mem(include_bytes!("../fonts/inter.ttf"))
            .unwrap();
        let serif = ctx
            .add_font_mem(include_bytes!("../fonts/dmserifdisplay.ttf"))
            .unwrap();
        Self {
            ctx,
            sans,
            serif,
            extra: HashMap::new(),
        }
    }
}

impl Fonts {
    pub fn register(&mut self, family: &str, bytes: &[u8]) -> Result<(), String> {
        static NEXT: AtomicU64 = AtomicU64::new(0);
        let name = family.trim().to_lowercase();
        if name.is_empty() {
            return Err("empty font family".into());
        }
        let metric_id = self
            .ctx
            .add_font_mem(bytes)
            .map_err(|e| format!("invalid font {name}: {e}"))?;
        self.extra.insert(
            name,
            Face {
                metric_id,
                bytes: bytes.into(),
                key: NEXT.fetch_add(1, Ordering::Relaxed),
            },
        );
        Ok(())
    }

    fn id(&self, name: &str, canvas: Option<&mut Canvas>) -> Option<FontId> {
        if let Some(face) = self.extra.get(name) {
            return match canvas {
                None => Some(face.metric_id),
                Some(c) => {
                    if let Some(&id) = c.fonts.get(&face.key) {
                        return Some(id);
                    }
                    let id = c.vg.add_font_mem(&face.bytes).ok()?;
                    c.fonts.insert(face.key, id);
                    Some(id)
                }
            };
        }
        match name {
            "serif" | "dm serif display" => Some(canvas.map_or(self.serif, |c| c.serif)),
            "sans-serif" | "inter" | "system-ui" => Some(canvas.map_or(self.sans, |c| c.sans)),
            _ => None,
        }
    }

    fn width(&self, text: &str, paint: &Paint) -> f32 {
        if text.is_empty() {
            return 0.;
        }
        self.ctx
            .measure_text(0., 0., text, paint)
            .map_or(0., |m| m.width())
    }
}

#[derive(Clone, Copy)]
enum Lead {
    Factor(f32),
    Pixels(f32),
}

#[derive(Clone)]
pub(crate) struct TextStyle {
    families: Vec<String>,
    axes: Vec<([u8; 4], f32)>,
    italic: bool,
    spacing: f32,
    height: Lead,
    decorate: TextDecoration,
    wrap: bool,
    wrap_word: bool,
    ellipsis: bool,
    pub selectable: bool,
}

impl Default for TextStyle {
    fn default() -> Self {
        Self {
            families: Vec::new(),
            axes: Vec::new(),
            italic: false,
            spacing: 0.,
            height: Lead::Factor(1.2),
            decorate: Default::default(),
            wrap: true,
            wrap_word: false,
            ellipsis: false,
            selectable: true,
        }
    }
}

fn number(s: &str) -> Result<f32, String> {
    s.trim()
        .parse::<f32>()
        .ok()
        .filter(|x| x.is_finite())
        .ok_or_else(|| format!("invalid text metric: {s}"))
}

fn families(s: &str) -> Result<Vec<String>, String> {
    let mut parser = cssparser::Parser::new(s);
    let mut list = Vec::new();
    loop {
        let name = if let Ok(quoted) = parser.try_parse(|p| p.expect_string_cloned()) {
            quoted.to_string()
        } else {
            let mut names = Vec::new();
            while let Ok(word) = parser.try_parse(|p| p.expect_ident_cloned()) {
                names.push(word.to_string())
            }
            names.join(" ")
        };
        if name.trim().is_empty() {
            return Err("empty font family".into());
        }
        list.push(name.to_lowercase());
        if parser.is_exhausted() {
            return Ok(list);
        }
        parser
            .expect_comma()
            .map_err(|_| "expected comma in font-family")?;
    }
}

impl TextStyle {
    pub fn inherit(&self) -> Self {
        Self {
            ellipsis: false,
            ..self.clone()
        }
    }

    pub fn set(&mut self, key: &str, v: &str) -> Result<bool, String> {
        let invalid = || format!("invalid {key}: {v}");
        match key {
            "font-family" => self.families = families(v)?,
            "font-style" => {
                self.italic = match v {
                    "italic" => true,
                    "normal" => false,
                    _ => return Err(invalid()),
                }
            }
            "font-variation-settings" => {
                self.axes.clear();
                if v != "normal" {
                    for setting in v.split(',') {
                        let (tag, n) = setting
                            .trim()
                            .split_once(char::is_whitespace)
                            .ok_or_else(invalid)?;
                        let raw = tag.trim_matches(['"', '\'']);
                        if !raw.is_ascii() {
                            return Err(invalid());
                        }
                        let axis = raw.as_bytes().try_into().map_err(|_| invalid())?;
                        self.axes.push((axis, number(n)?));
                    }
                }
            }
            "letter-spacing" => {
                self.spacing = match v {
                    "normal" => 0.,
                    _ => number(v.strip_suffix("px").unwrap_or(v))?,
                }
            }
            "line-height" => {
                let h = if v == "normal" {
                    Lead::Factor(1.2)
                } else if let Some(px) = v.strip_suffix("px") {
                    Lead::Pixels(number(px)?)
                } else if let Some(pct) = v.strip_suffix('%') {
                    Lead::Factor(number(pct)? / 100.)
                } else {
                    Lead::Factor(number(v)?)
                };
                match h {
                    Lead::Pixels(n) | Lead::Factor(n) if n < 0. => return Err(invalid()),
                    _ => self.height = h,
                }
            }
            "white-space" => {
                self.wrap = match v {
                    "normal" | "pre-wrap" => true,
                    "pre" | "nowrap" => false,
                    _ => return Err(invalid()),
                }
            }
            "overflow-wrap" => {
                self.wrap_word = match v {
                    "anywhere" | "break-word" => true,
                    "normal" => false,
                    _ => return Err(invalid()),
                }
            }
            "text-overflow" => {
                self.ellipsis = match v {
                    "ellipsis" => true,
                    "clip" => false,
                    _ => return Err(invalid()),
                }
            }
            "user-select" => {
                self.selectable = match v {
                    "none" => false,
                    "auto" | "text" => true,
                    _ => return Err(invalid()),
                }
            }
            "text-decoration" | "text-decoration-line" => {
                let mut d = TextDecoration::default();
                if v != "none" {
                    for item in v.split_whitespace() {
                        match item {
                            "underline" => d.underline = true,
                            "overline" => d.overline = true,
                            "line-through" => d.strikethrough = true,
                            _ => return Err(invalid()),
                        }
                    }
                }
                self.decorate = d;
            }
            _ => return Ok(false),
        }
        Ok(true)
    }

    fn paint(
        &self,
        fonts: &Fonts,
        mut canvas: Option<&mut Canvas>,
        size: f32,
        weight: f32,
        color: Color,
    ) -> Paint {
        let mut p = Paint::color(color);
        let mut ids = Vec::new();
        for name in self
            .families
            .iter()
            .map(String::as_str)
            .chain(["sans-serif", "serif"])
        {
            if let Some(id) = fonts.id(name, canvas.as_deref_mut())
                && !ids.contains(&id)
            {
                ids.push(id);
            }
            if ids.len() == 8 {
                break;
            }
        }
        p.set_font(&ids);
        p.set_font_size(size);
        p.set_letter_spacing(self.spacing);
        p.set_font_weight(weight);
        if self.italic {
            p.set_font_italic(true);
        }
        for (tag, value) in &self.axes {
            p.set_font_variation(tag, *value);
        }
        p.set_text_decoration(self.decorate);
        p
    }

    fn leading(&self, size: f32) -> f32 {
        match self.height {
            Lead::Pixels(n) => n,
            Lead::Factor(n) => size * n,
        }
    }

    fn lines(&self, fonts: &Fonts, text: &str, p: &Paint, width: Option<f32>) -> Vec<Range<usize>> {
        let mut lines = Vec::new();
        let mut start = 0;
        for paragraph in text.split('\n') {
            let end = start + paragraph.len();
            if let Some(limit) = width.filter(|w| self.wrap && fonts.width(paragraph, p) > *w) {
                let mut line = start;
                for (i, word) in paragraph.split_word_bound_indices() {
                    let i = start + i;
                    let stop = i + word.len();
                    if word.trim().is_empty() {
                        continue;
                    }
                    if line < i && fonts.width(&text[line..stop], p) > limit {
                        let trimmed = text[line..i].trim_end();
                        if !trimmed.is_empty() {
                            lines.push(line..line + trimmed.len())
                        }
                        line = i;
                    }
                    if self.wrap_word && fonts.width(word, p) > limit {
                        for (offset, grapheme) in word.grapheme_indices(true) {
                            let pos = i + offset;
                            if pos > line
                                && fonts.width(&text[line..pos + grapheme.len()], p) > limit
                            {
                                lines.push(line..pos);
                                line = pos;
                            }
                        }
                    }
                }
                lines.push(line..end);
            } else {
                lines.push(start..end)
            }
            start = end + 1;
        }
        lines
    }

    pub fn measure(
        &self,
        fonts: &Fonts,
        text: &str,
        size: f32,
        weight: f32,
        max_width: Option<f32>,
    ) -> (f32, f32) {
        if text.is_empty() {
            return (0., 0.);
        }
        let p = self.paint(fonts, None, size, weight, Color::white());
        let lines = self.lines(fonts, text, &p, max_width);
        let w = lines
            .iter()
            .map(|line| fonts.width(&text[line.clone()], &p))
            .fold(0., f32::max);
        (w.ceil(), (lines.len() as f32 * self.leading(size)).ceil())
    }
}

// Byte offsets refer to the source string, including for an ellipsized line.
struct TextLine<'a> {
    start: usize,
    end: usize,
    visible: Cow<'a, str>,
    bounds: Rect,
}

impl TextStyle {
    fn positioned<'a>(
        &self,
        fonts: &Fonts,
        r: Rect,
        text: &'a str,
        p: &Paint,
        align: Align,
    ) -> Vec<TextLine<'a>> {
        let lines = self.lines(fonts, text, p, Some(r.w));
        let leading = self.leading(p.font_size());
        let top = r.y + (r.h - lines.len() as f32 * leading).max(0.) * 0.5;
        lines
            .into_iter()
            .enumerate()
            .map(|(i, range)| {
                let mut end = range.end;
                let original = &text[range.clone()];
                let mut width = fonts.width(original, p);
                let visible = if self.ellipsis && width > r.w {
                    let available = r.w - fonts.width("…", p);
                    let stops = original
                        .grapheme_indices(true)
                        .map(|(i, _)| i)
                        .collect::<Vec<_>>();
                    let count =
                        stops.partition_point(|&i| fonts.width(&original[..i], p) <= available);
                    let short = if count == 0 {
                        ""
                    } else {
                        original[..stops[count - 1]].trim_end()
                    };
                    end = range.start + short.len();
                    let line = if available < 0. {
                        String::new()
                    } else {
                        format!("{short}…")
                    };
                    width = fonts.width(&line, p);
                    Cow::Owned(line)
                } else {
                    Cow::Borrowed(original)
                };
                let x = match align {
                    Align::Left => r.x,
                    Align::Center => r.x + (r.w - width) * 0.5,
                    Align::Right => r.x + r.w - width,
                };
                TextLine {
                    start: range.start,
                    end,
                    visible,
                    bounds: Rect::new(x, top + i as f32 * leading, width, leading),
                }
            })
            .collect()
    }

    /// Return the nearest grapheme boundary for selection in logical coordinates.
    pub fn index_at(&self, fonts: &Fonts, r: Rect, text: &str, s: &Style, x: f32, y: f32) -> usize {
        let p = self.paint(fonts, None, s.size, s.weight, s.color);
        let lines = self.positioned(fonts, r, text, &p, s.align);
        let Some(line) = lines
            .iter()
            .find(|l| y < l.bounds.y + l.bounds.h)
            .or_else(|| lines.last())
        else {
            return 0;
        };
        let mut previous = 0.;
        let source = &text[line.start..line.end];
        for (i, g) in source.grapheme_indices(true) {
            let width = fonts.width(&source[..i + g.len()], &p);
            if x < line.bounds.x + (previous + width) * 0.5 {
                return line.start + i;
            }
            previous = width;
        }
        line.end
    }

    pub fn draw(
        &self,
        fonts: &Fonts,
        c: &mut Canvas,
        r: Rect,
        text: &str,
        s: &Style,
        selection: Option<Range<usize>>,
    ) {
        let metrics = self.paint(fonts, None, s.size, s.weight, s.color);
        let paint = self.paint(fonts, Some(c), s.size, s.weight, s.color);
        for line in self.positioned(fonts, r, text, &metrics, s.align) {
            if line.visible.is_empty() {
                continue;
            }
            let b = line.bounds;
            if self.selectable
                && let Some(range) = &selection
            {
                let lo = range.start.max(line.start);
                let hi = range.end.min(line.end);
                if lo < hi && text.is_char_boundary(lo) && text.is_char_boundary(hi) {
                    let start = fonts.width(&text[line.start..lo], &metrics);
                    let end = fonts.width(&text[line.start..hi], &metrics);
                    c.rect(
                        Rect::new(b.x + start, b.y, end - start, b.h),
                        1.,
                        &Paint::color(Color::rgba(107, 135, 255, 115)),
                    );
                }
            }
            let row = Rect::new(r.x, b.y, r.w, b.h);
            s.decoration
                .text_shadows(c, row, &line.visible, &paint, s.align);
            c.text(row, &line.visible, paint.clone(), s.align);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn dynamic_family_fallback_and_measurement() {
        let mut fonts = Fonts::default();
        fonts
            .register("Book", include_bytes!("../fonts/dmserifdisplay.ttf"))
            .unwrap();
        let mut style = TextStyle::default();
        style
            .set("font-family", r#""Missing", Book, sans-serif"#)
            .unwrap();
        let a = style.measure(&fonts, "Canto Canvas", 25., 400., None);
        style.set("font-family", "serif").unwrap();
        assert_eq!(a, style.measure(&fonts, "Canto Canvas", 25., 400., None));
        style.set("letter-spacing", "2px").unwrap();
        assert!(style.measure(&fonts, "Canto Canvas", 25., 400., None).0 > a.0);
    }
    #[test]
    fn selection_respects_graphemes_and_ellipsis() {
        let fonts = Fonts::default();
        let mut t = TextStyle::default();
        t.set("white-space", "nowrap").unwrap();
        t.set("text-overflow", "ellipsis").unwrap();
        let s = Style::default();
        let text = "e\u{301} and a long line";
        let p = t.paint(&fonts, None, s.size, s.weight, s.color);
        let width = fonts.width("e\u{301}…", &p) + 0.2;
        let r = Rect::new(0., 0., width, 30.);
        let lines = t.positioned(&fonts, r, text, &p, Align::Left);
        assert_eq!(&*lines[0].visible, "e\u{301}…");
        assert_eq!(t.index_at(&fonts, r, text, &s, -20., 0.), 0);
        assert_eq!(t.index_at(&fonts, r, text, &s, 999., 0.), 3);
    }

    #[test]
    fn wrap_preserves_graphemes_and_hard_breaks() {
        let fonts = Fonts::default();
        let mut style = TextStyle::default();
        style.set("line-height", "22px").unwrap();
        style.set("overflow-wrap", "anywhere").unwrap();
        let text = "e\u{301}X\nY";
        assert_eq!(style.measure(&fonts, text, 16., 400., Some(1.)).1, 66.);
        style.set("white-space", "nowrap").unwrap();
        assert_eq!(style.measure(&fonts, text, 16., 400., Some(1.)).1, 44.);
    }
}
