//! Shared metrics and wrapping for Taffy measurement and GPU text drawing.
use canto_paint::emoji;
mod mixed;
use mixed::MixedLine;
pub(crate) mod paragraph;
use crate::{
    paint::{Align, Canvas, Color, Paint, Rect},
    style::Style,
};
use femtovg::{FontId, TextContext, TextDecoration};
use std::{cell::RefCell, rc::Rc};
use std::{
    collections::HashMap,
    ops::Range,
    sync::atomic::{AtomicU64, Ordering},
};
use unicode_segmentation::UnicodeSegmentation;

pub(crate) use canto_paint::Glyph;

struct Face {
    key: u64,
    metric_id: FontId,
    bytes: Vec<u8>,
}

pub(crate) struct Fonts {
    ctx: TextContext,
    revision: u64,
    sans: FontId,
    serif: FontId,
    extra: HashMap<String, Face>,
    fallback: Vec<String>,
}

impl Default for Fonts {
    fn default() -> Self {
        let ctx = TextContext::default();
        let sans = ctx.add_font_mem(canto_paint::SANS_FONT).unwrap();
        let serif = ctx.add_font_mem(canto_paint::SERIF_FONT).unwrap();
        Self {
            ctx,
            revision: 0,
            sans,
            serif,
            extra: HashMap::new(),
            fallback: Vec::new(),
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
        self.revision = self.revision.wrapping_add(1);
        if !self.extra.contains_key(&name) {
            self.fallback.push(name.clone());
        }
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
                Some(c) => c.cached_font(face.key, &face.bytes),
            };
        }
        match name {
            "serif" | "dm serif display" => Some(canvas.map_or(self.serif, |c| c.serif)),
            "sans-serif" | "inter" | "system-ui" => Some(canvas.map_or(self.sans, |c| c.sans)),
            _ => None,
        }
    }

    fn mixed(&self, text: &str, p: &Paint) -> Option<MixedLine> {
        MixedLine::new(text, p, |part| self.ctx.measure_text(0., 0., part, p).ok())
    }

    fn width(&self, text: &str, paint: &Paint) -> f32 {
        if let Some(line) = self.mixed(text, paint) {
            return line.width;
        }
        self.text_width(text, paint)
    }

    fn text_width(&self, text: &str, paint: &Paint) -> f32 {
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

/// Each element retains only its last wrap, bounded to typical label and paragraph sizes.
struct Wrap {
    revision: u64,
    size: f32,
    weight: Option<f32>,
    width: Option<f32>,
    text: String,
    lines: Rc<[Range<usize>]>,
    placement: RefCell<Option<Placement>>,
}

#[derive(Clone, Copy, Default, PartialEq)]
enum DecorationStyle {
    #[default]
    Solid,
    Dashed,
    Dotted,
    Double,
    Wavy,
}
#[derive(Clone, Copy, Default, PartialEq)]
enum Case {
    #[default]
    Original,
    Upper,
    Lower,
    Capitalize,
}
/// Keep source boundaries when uppercasing expands a grapheme (e.g. ß)
/// or a tab spans several display spaces.
enum DisplayText<'a> {
    Original(&'a str),
    Converted(Rc<Conversion>),
}
struct Conversion {
    source: String,
    value: String,
    offsets: Vec<(usize, usize)>,
}
impl DisplayText<'_> {
    fn text(&self) -> &str {
        match self {
            Self::Original(text) => text,
            Self::Converted(c) => &c.value,
        }
    }
    fn source(&self, pos: usize) -> usize {
        let Self::Converted(c) = self else { return pos };
        let i = c
            .offsets
            .partition_point(|&(visible, _)| visible <= pos)
            .saturating_sub(1);
        let (left, start) = c.offsets[i];
        if let Some(&(right, end)) = c.offsets.get(i + 1)
            && pos - left >= right - pos
        {
            return end;
        }
        start
    }
    fn visible(&self, pos: usize) -> usize {
        let Self::Converted(c) = self else { return pos };
        c.offsets[c
            .offsets
            .partition_point(|&(_, src)| src <= pos)
            .saturating_sub(1)]
        .0
    }
}

#[derive(Clone, Default)]
struct DecorationOptions {
    color: Option<Color>,
    thickness: Option<f32>,
    offset: f32,
    under: bool,
    pattern: DecorationStyle,
}
impl DecorationOptions {
    fn custom(&self) -> bool {
        self.color.is_some()
            || self.thickness.is_some()
            || self.offset != 0.
            || self.under
            || self.pattern != DecorationStyle::Solid
    }
    fn stroke(&self, c: &mut Canvas, rect: Rect, y: f32, s: &Style) {
        let mut ink = Paint::color(self.color.unwrap_or(s.color));
        let stroke = self.thickness.unwrap_or_else(|| (s.size / 16.).max(1.));
        if stroke <= 0. || rect.w <= 0. {
            return;
        }
        ink.set_line_width(stroke);
        let end = rect.x + rect.w;
        let mut path = crate::paint::Path::new();
        path.move_to(rect.x, y);
        match self.pattern {
            DecorationStyle::Dotted => {
                ink.set_line_cap(femtovg::LineCap::Round);
                ink.set_line_dash(&[0.01, 2.5 * stroke.max(0.5)]);
            }
            DecorationStyle::Dashed => {
                ink.set_line_dash(&[stroke.max(0.5) * 3., stroke.max(0.5) * 2.])
            }
            DecorationStyle::Double => {
                path.line_to(end, y);
                path.move_to(rect.x, y + stroke * 2.);
                path.line_to(end, y + stroke * 2.);
                c.vg.stroke_path(&path, &ink);
                return;
            }
            DecorationStyle::Wavy => {
                let count = (rect.w / (stroke * 3.).max(3.)).ceil().min(4096.) as usize;
                let step = rect.w / count as f32;
                for i in 0..count {
                    let x = rect.x + i as f32 * step;
                    let h = if i % 2 == 0 {
                        1.6 * stroke
                    } else {
                        -1.6 * stroke
                    };
                    path.bezier_to(x + step * 0.25, y + h, x + step * 0.75, y + h, x + step, y);
                }
                c.vg.stroke_path(&path, &ink);
                return;
            }
            DecorationStyle::Solid => (),
        }
        path.line_to(end, y);
        c.vg.stroke_path(&path, &ink);
    }
}

#[derive(Clone)]
pub(crate) struct TextStyle {
    // Sign selects the column progression of sideways writing.
    sideways: i8,
    families: Vec<String>,
    axes: Vec<([u8; 4], f32)>,
    italic: bool,
    spacing: f32,
    height: Lead,
    decorate: TextDecoration,
    decoration: DecorationOptions,
    case: Case,
    tabs: Option<usize>,
    indent: f32,
    max_lines: Option<usize>,
    block_ellipsis: bool,
    last: Option<Align>,
    break_all: bool,
    width_axis: Option<f32>,
    optical: Option<bool>,
    wrap: bool,
    wrap_word: bool,
    emergency_only: bool,
    ellipsis: bool,
    pub selectable: bool,
    wrap_cache: RefCell<Option<Rc<Wrap>>>,
    conversion: RefCell<Option<Rc<Conversion>>>,
}

impl Default for TextStyle {
    fn default() -> Self {
        Self {
            sideways: 0,
            families: Vec::new(),
            axes: Vec::new(),
            italic: false,
            spacing: 0.,
            height: Lead::Factor(1.2),
            decorate: Default::default(),
            decoration: Default::default(),
            case: Case::Original,
            tabs: None,
            indent: 0.,
            max_lines: None,
            block_ellipsis: false,
            last: None,
            break_all: false,
            width_axis: None,
            optical: None,
            wrap: true,
            wrap_word: false,
            emergency_only: false,
            ellipsis: false,
            selectable: true,
            wrap_cache: Default::default(),
            conversion: Default::default(),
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
    pub fn sideways(&self) -> bool {
        self.sideways != 0
    }

    pub fn inherit(&self) -> Self {
        Self {
            ellipsis: false,
            max_lines: None,
            block_ellipsis: false,
            wrap_cache: Default::default(),
            conversion: Default::default(),
            ..self.clone()
        }
    }

    pub fn set(&mut self, key: &str, v: &str) -> Result<bool, String> {
        self.wrap_cache.get_mut().take();
        self.conversion.get_mut().take();
        let invalid = || format!("invalid {key}: {v}");
        match key {
            "writing-mode" => {
                self.sideways = match v {
                    "horizontal-tb" => 0,
                    "sideways-rl" => 1,
                    "sideways-lr" => -1,
                    _ => return Err(invalid()),
                }
            }
            "font-width" | "font-stretch" => {
                let axis = match v {
                    "normal" => 100.,
                    "condensed" => 75.,
                    "semi-condensed" => 87.5,
                    "expanded" => 125.,
                    "semi-expanded" => 112.5,
                    "extra-condensed" => 62.5,
                    "ultra-condensed" => 50.,
                    "extra-expanded" => 150.,
                    "ultra-expanded" => 200.,
                    _ => number(v.strip_suffix('%').ok_or_else(invalid)?)?,
                };
                if axis <= 0. {
                    return Err(invalid());
                }
                self.width_axis = Some(axis)
            }
            "font-optical-sizing" => {
                self.optical = Some(match v {
                    "auto" => true,
                    "none" => false,
                    _ => return Err(invalid()),
                })
            }
            "text-decoration-color" => {
                self.decoration.color = if v == "currentColor" {
                    None
                } else {
                    Some(crate::style::color(v)?)
                }
            }
            "text-decoration-style" => {
                self.decoration.pattern = match v {
                    "solid" => DecorationStyle::Solid,
                    "wavy" => DecorationStyle::Wavy,
                    "double" => DecorationStyle::Double,
                    "dashed" => DecorationStyle::Dashed,
                    "dotted" => DecorationStyle::Dotted,
                    _ => return Err(invalid()),
                }
            }
            "text-decoration-thickness" => {
                self.decoration.thickness = match v {
                    "auto" | "from-font" => None,
                    _ => {
                        let n = number(v.strip_suffix("px").unwrap_or(v))?;
                        if n < 0. {
                            return Err(invalid());
                        }
                        Some(n)
                    }
                }
            }
            "text-underline-offset" => {
                self.decoration.offset = if v == "auto" {
                    0.
                } else {
                    number(v.strip_suffix("px").unwrap_or(v))?
                }
            }
            "text-underline-position" => {
                self.decoration.under = match v {
                    "auto" => false,
                    "under" => true,
                    _ => return Err(invalid()),
                }
            }
            "text-transform" => {
                self.case = match v {
                    "none" => Case::Original,
                    "uppercase" => Case::Upper,
                    "lowercase" => Case::Lower,
                    "capitalize" => Case::Capitalize,
                    _ => return Err(invalid()),
                }
            }
            "text-indent" => self.indent = number(v.strip_suffix("px").unwrap_or(v))?,
            "tab-size" => {
                self.tabs = Some(
                    v.parse::<usize>()
                        .ok()
                        .filter(|&n| (1..=64).contains(&n))
                        .ok_or_else(invalid)?,
                )
            }
            "word-break" => {
                self.break_all = match v {
                    "normal" => false,
                    "break-all" => true,
                    _ => return Err(invalid()),
                }
            }
            "max-lines" | "line-clamp" => {
                self.max_lines = if v == "none" {
                    None
                } else {
                    Some(
                        v.parse::<usize>()
                            .ok()
                            .filter(|&n| n > 0)
                            .ok_or_else(invalid)?,
                    )
                };
                self.block_ellipsis = key == "line-clamp";
            }
            "text-align-last" => {
                self.last = match v {
                    "auto" => None,
                    "left" => Some(Align::Left),
                    "center" => Some(Align::Center),
                    "right" => Some(Align::Right),
                    _ => return Err(invalid()),
                }
            }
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
                self.emergency_only = v == "break-word";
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
            .chain(fonts.fallback.iter().map(String::as_str))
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
        if let Some(width) = self.width_axis {
            p.set_font_variation(b"wdth", width)
        }
        if self.optical == Some(true) {
            p.set_font_variation(b"opsz", size * 0.75)
        }
        for (tag, value) in &self.axes {
            p.set_font_variation(tag, *value);
        }
        if !self.decoration.custom() {
            p.set_text_decoration(self.decorate);
        }
        p
    }

    fn display<'a>(&self, source: &'a str) -> DisplayText<'a> {
        if self.case == Case::Original && (self.tabs.is_none() || !source.contains('\t')) {
            return DisplayText::Original(source);
        }
        if let Some(c) = self.conversion.borrow().as_ref()
            && c.source == source
        {
            return DisplayText::Converted(Rc::clone(c));
        }
        let mut value = String::new();
        let mut offsets = vec![];
        let mut start = true;
        for (i, g) in source.grapheme_indices(true) {
            offsets.push((value.len(), i));
            if g == "\t"
                && let Some(tabs) = self.tabs
            {
                value.extend(std::iter::repeat_n(' ', tabs))
            } else {
                match self.case {
                    Case::Upper => value.push_str(&g.to_uppercase()),
                    Case::Lower => value.push_str(&g.to_lowercase()),
                    Case::Capitalize if start => value.push_str(&g.to_uppercase()),
                    _ => value.push_str(g),
                }
            }
            start = g.chars().all(char::is_whitespace);
        }
        offsets.push((value.len(), source.len()));
        // Bound the source copy and offset storage independently. Different
        // sources can produce the same display text but distinct byte maps.
        let retain = source.len() <= 8192 && value.len() <= 8192 && offsets.len() <= 513;
        let converted = Rc::new(Conversion {
            source: if retain {
                source.to_owned()
            } else {
                String::new()
            },
            value,
            offsets,
        });
        if retain {
            self.conversion.replace(Some(Rc::clone(&converted)));
        }
        DisplayText::Converted(converted)
    }
    fn leading(&self, size: f32) -> f32 {
        match self.height {
            Lead::Pixels(n) => n,
            Lead::Factor(n) => size * n,
        }
    }

    fn lines(
        &self,
        fonts: &Fonts,
        text: &str,
        p: &Paint,
        width: Option<f32>,
    ) -> Rc<[Range<usize>]> {
        if let Some(cache) = self.wrap_cache.borrow().as_ref()
            && cache.revision == fonts.revision
            && cache.width == width
            && cache.size == p.font_size()
            && cache.weight == p.font_weight()
            && cache.text == text
        {
            return cache.lines.clone();
        }
        let mut lines = Vec::new();
        let mut start = 0;
        for paragraph in text.split('\n') {
            let end = start + paragraph.len();
            let indent = if start == 0 { self.indent } else { 0. };
            if let Some(full) =
                width.filter(|w| self.wrap && fonts.width(paragraph, p) + indent > *w)
            {
                let mut line = start;
                let mut limit = full - indent;
                if self.break_all {
                    for (offset, grapheme) in paragraph.grapheme_indices(true) {
                        let pos = start + offset;
                        if pos > line && fonts.width(&text[line..pos + grapheme.len()], p) > limit {
                            lines.push(line..pos);
                            line = pos;
                            limit = full;
                        }
                    }
                    lines.push(line..end);
                    start = end + 1;
                    continue;
                }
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
                        limit = full;
                    }
                    if self.wrap_word && fonts.width(word, p) > limit {
                        for (offset, grapheme) in word.grapheme_indices(true) {
                            let pos = i + offset;
                            if pos > line
                                && fonts.width(&text[line..pos + grapheme.len()], p) > limit
                            {
                                lines.push(line..pos);
                                line = pos;
                                limit = full;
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
        if let Some(n) = self.max_lines {
            lines.truncate(n)
        }
        let lines: Rc<[_]> = lines.into();
        if text.len() <= 8192 && lines.len() <= 128 {
            self.wrap_cache.replace(Some(Rc::new(Wrap {
                size: p.font_size(),
                weight: p.font_weight(),
                width,
                revision: fonts.revision,
                text: text.into(),
                lines: lines.clone(),
                placement: Default::default(),
            })));
        }
        lines
    }

    /// Emergency break-word opportunities apply only at actual widths.
    /// They do not shrink the min-content contribution of an unbreakable word.
    pub fn layout_measure(
        &self,
        fonts: &Fonts,
        text: &str,
        size: f32,
        weight: f32,
        limit: Option<f32>,
        min_content: bool,
    ) -> (f32, f32) {
        if min_content && self.emergency_only {
            let intrinsic = Self {
                wrap_word: false,
                wrap_cache: Default::default(),
                ..self.clone()
            };
            intrinsic.measure(fonts, text, size, weight, limit)
        } else {
            self.measure(fonts, text, size, weight, limit)
        }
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
        let display = self.display(text);
        let text = display.text();
        let p = self.paint(fonts, None, size, weight, Color::white());
        let lines = self.lines(fonts, text, &p, max_width);
        let w = lines
            .iter()
            .map(|line| {
                fonts.width(&text[line.clone()], &p)
                    + if line.start == 0 { self.indent } else { 0. }
            })
            .fold(0., f32::max);
        (w.ceil(), (lines.len() as f32 * self.leading(size)).ceil())
    }
}

// Byte offsets refer to the source string, including for an ellipsized line.
struct TextLine {
    start: usize,
    end: usize,
    truncated: Option<String>,
    mixed: Option<MixedLine>,
    selection: std::cell::OnceCell<LineMap>,
    bounds: Rect,
}
impl TextLine {
    // Most labels are never selected. Build grapheme stops on first use
    // and share the map between pointer hit testing and selection painting.
    fn selection_map(&self, fonts: &Fonts, text: &str, p: &Paint) -> Option<&LineMap> {
        if let Some(map) = self.selection.get() {
            return Some(map);
        }
        let visible = self.visible(text);
        let map = if let Some(mixed) = &self.mixed {
            mixed.map(visible)
        } else {
            LineMap::new(visible, &fonts.ctx.measure_text(0., 0., visible, p).ok()?)
        };
        Some(self.selection.get_or_init(|| map))
    }
    fn visible<'a>(&'a self, text: &'a str) -> &'a str {
        self.truncated
            .as_deref()
            .unwrap_or_else(|| &text[self.start..self.end])
    }
}
struct Placement {
    rect: [f32; 4],
    align: Align,
    lines: Rc<[TextLine]>,
}

impl TextStyle {
    fn positioned(
        &self,
        fonts: &Fonts,
        r: Rect,
        text: &str,
        p: &Paint,
        align: Align,
    ) -> Rc<[TextLine]> {
        let lines = self.lines(fonts, text, p, Some(r.w));
        // The wrap already keys text, font revision, size, weight and width.
        // Oversized input bypasses it and must never reuse a prior placement.
        let wrap = self.wrap_cache.borrow();
        let cached = wrap.as_ref().filter(|w| Rc::ptr_eq(&w.lines, &lines));
        let rect = [r.x, r.y, r.w, r.h];
        if let Some(w) = cached
            && let Some(layout) = w.placement.borrow().as_ref()
            && layout.rect == rect
            && layout.align == align
        {
            return Rc::clone(&layout.lines);
        }
        let leading = self.leading(p.font_size());
        let top = r.y + (r.h - lines.len() as f32 * leading).max(0.) * 0.5;
        let positioned: Rc<[TextLine]> = lines
            .iter()
            .enumerate()
            .map(|(i, range)| {
                let last = i + 1 == lines.len();
                let align = if last {
                    self.last.unwrap_or(align)
                } else {
                    align
                };
                let indent = if i == 0 { self.indent } else { 0. };
                let r = Rect {
                    x: r.x + indent,
                    w: (r.w - indent).max(0.),
                    ..r
                };
                let mut end = range.end;
                let original = &text[range.clone()];
                let mut mixed = fonts.mixed(original, p);
                let mut width = mixed
                    .as_ref()
                    .map_or_else(|| fonts.text_width(original, p), |m| m.width);
                let truncated = if (self.ellipsis && width > r.w)
                    || (self.block_ellipsis && last && range.end < text.len())
                {
                    let available = r.w - fonts.width("…", p);
                    let stops = original
                        .grapheme_indices(true)
                        .map(|(i, _)| i)
                        .chain([original.len()])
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
                    mixed = fonts.mixed(&line, p);
                    width = mixed
                        .as_ref()
                        .map_or_else(|| fonts.text_width(&line, p), |m| m.width);
                    Some(line)
                } else {
                    None
                };
                let x = match align {
                    Align::Left => r.x,
                    Align::Center => r.x + (r.w - width) * 0.5,
                    Align::Right => r.x + r.w - width,
                };
                TextLine {
                    start: range.start,
                    end,
                    truncated,
                    mixed,
                    selection: Default::default(),
                    bounds: Rect::new(x, top + i as f32 * leading, width, leading),
                }
            })
            .collect();
        if let Some(w) = cached {
            w.placement.replace(Some(Placement {
                rect,
                align,
                lines: Rc::clone(&positioned),
            }));
        }
        positioned
    }

    /// Return the nearest grapheme boundary for selection in logical coordinates.
    pub fn index_at(&self, fonts: &Fonts, r: Rect, text: &str, s: &Style, x: f32, y: f32) -> usize {
        let display = self.display(text);
        let text = display.text();
        let (r, x, y) = match self.sideways {
            1 => (Rect::new(0., 0., r.h, r.w), y - r.y, r.x + r.w - x),
            -1 => (Rect::new(0., 0., r.h, r.w), r.y + r.h - y, x - r.x),
            _ => (r, x, y),
        };
        let p = self.paint(fonts, None, s.size, s.weight, s.color);
        let lines = self.positioned(fonts, r, text, &p, s.align);
        let Some(line) = lines
            .iter()
            .find(|l| y < l.bounds.y + l.bounds.h)
            .or_else(|| lines.last())
        else {
            return 0;
        };
        let Some(map) = line.selection_map(fonts, text, &p) else {
            return display.source(line.start);
        };
        display.source((line.start + map.hit(x - line.bounds.x)).min(line.end))
    }

    pub fn draw(
        &self,
        fonts: &Fonts,
        c: &mut Canvas,
        r: Rect,
        text: &str,
        (s, ink): (&Style, Color),
        selection: Option<Range<usize>>,
    ) {
        let display = self.display(text);
        let text = display.text();
        let selection = selection.map(|r| display.visible(r.start)..display.visible(r.end));
        let r = if self.sideways() {
            c.vg.save();
            let m = if self.sideways > 0 {
                femtovg::Transform2D::new(0., 1., -1., 0., r.x + r.w, r.y)
            } else {
                femtovg::Transform2D::new(0., -1., 1., 0., r.x, r.y + r.h)
            };
            c.vg.set_transform(&m);
            Rect::new(0., 0., r.h, r.w)
        } else {
            r
        };
        let metrics = self.paint(fonts, None, s.size, s.weight, s.color);
        let paint = self.paint(fonts, Some(c), s.size, s.weight, ink);
        for line in self.positioned(fonts, r, text, &metrics, s.align).iter() {
            let visible = line.visible(text);
            if visible.is_empty() {
                continue;
            }
            let b = line.bounds;
            let mixed = &line.mixed;
            if self.selectable
                && let Some(range) = &selection
            {
                let lo = range.start.max(line.start);
                let hi = range.end.min(line.end);
                if lo < hi
                    && text.is_char_boundary(lo)
                    && text.is_char_boundary(hi)
                    && let Some(map) = line.selection_map(fonts, text, &metrics)
                {
                    for (x, w) in map.highlight(lo - line.start..hi - line.start) {
                        c.rect(
                            Rect::new(b.x + x, b.y, w, b.h),
                            1.,
                            &Paint::color(Color::rgba(107, 135, 255, 115)),
                        );
                    }
                }
            }
            if let Some(mixed) = mixed {
                mixed.draw(c, b, visible, &paint, s.color.a, |c, b, part, p| {
                    s.decoration.text_shadows(c, b, part, p, Align::Left)
                });
            } else {
                s.decoration
                    .text_shadows(c, b, visible, &paint, Align::Left);
                c.text(b, visible, paint.clone(), Align::Left);
            }
            if self.decoration.custom() {
                let mid = b.y + b.h * 0.5;
                if self.decorate.underline {
                    self.decoration.stroke(
                        c,
                        b,
                        mid + s.size * (if self.decoration.under { 0.62 } else { 0.45 })
                            + self.decoration.offset,
                        s,
                    );
                }
                if self.decorate.overline {
                    self.decoration.stroke(c, b, mid - s.size * 0.48, s);
                }
                if self.decorate.strikethrough {
                    self.decoration.stroke(c, b, mid, s);
                }
            }
        }
        if self.sideways() {
            c.vg.restore();
        }
    }
}

pub(crate) use canto_text::LineMap;

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn dynamic_family_fallback_and_measurement() {
        let mut fonts = Fonts::default();
        fonts.register("Book", canto_paint::SERIF_FONT).unwrap();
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
        assert_eq!(lines[0].visible(text), "e\u{301}…");
        assert_eq!(t.index_at(&fonts, r, text, &s, -20., 0.), 0);
        assert_eq!(t.index_at(&fonts, r, text, &s, 999., 0.), 3);
    }

    #[test]
    fn conversion_keeps_source_boundaries_when_display_text_matches() {
        let mut style = TextStyle::default();
        style.set("text-transform", "uppercase").unwrap();
        let a = style.display("ß");
        let b = style.display("ss");
        assert_eq!(a.text(), b.text());
        assert_eq!((a.source(1), b.source(1)), (2, 1));
        let again = style.display("ss");
        assert!(std::ptr::eq(b.text(), again.text()));
        style.set("text-transform", "lowercase").unwrap();
        assert_eq!(style.display("ss").text(), "ss");
        let long = "a".repeat(513);
        style.display(&long);
        assert_eq!(style.conversion.borrow().as_ref().unwrap().source, "ss");
    }
    #[test]
    fn placement_tracks_text_metrics_font_revision_and_bounds() {
        let mut fonts = Fonts::default();
        let mut style = TextStyle::default();
        style.set("white-space", "nowrap").unwrap();
        style.set("text-overflow", "ellipsis").unwrap();
        let p = style.paint(&fonts, None, 14., 400., Color::white());
        let r = Rect::new(10., 20., 52., 32.);
        let label = "İstanbul • 🌍";
        let first = style.positioned(&fonts, r, label, &p, Align::Left);
        assert!(Rc::ptr_eq(
            &first,
            &style.positioned(&fonts, r, label, &p, Align::Left)
        ));
        assert!(first[0].visible(label).ends_with('…'));
        let short = style.positioned(&fonts, r, "X", &p, Align::Left);
        assert_eq!(short[0].visible("X"), "X");
        let right = style.positioned(&fonts, r, "X", &p, Align::Right);
        assert!(right[0].bounds.x > short[0].bounds.x);
        let moved = style.positioned(&fonts, Rect { y: 50., ..r }, "X", &p, Align::Right);
        assert_eq!(moved[0].bounds.y, right[0].bounds.y + 30.);
        let wide = Rect { w: 300., ..r };
        let full = style.positioned(&fonts, wide, label, &p, Align::Left);
        assert_eq!(full[0].visible(label), label);
        fonts.register("Other", canto_paint::SERIF_FONT).unwrap();
        let next = style.positioned(&fonts, wide, label, &p, Align::Left);
        assert!(!Rc::ptr_eq(&next, &full));
        style.set("letter-spacing", "2px").unwrap();
        let paint = style.paint(&fonts, None, 14., 400., Color::white());
        let spaced = style.positioned(&fonts, wide, label, &paint, Align::Left);
        assert!(spaced[0].bounds.w > next[0].bounds.w);
        let big = "w".repeat(8193);
        let long = style.positioned(&fonts, wide, &big, &paint, Align::Left);
        assert!(!Rc::ptr_eq(&long, &spaced));
        assert!(Rc::ptr_eq(
            &spaced,
            &style.positioned(&fonts, wide, label, &paint, Align::Left)
        ));
    }

    #[test]
    fn caret_maps_keep_grapheme_boundaries_for_simple_and_clustered_text() {
        let fonts = Fonts::default();
        let p = TextStyle::default().paint(&fonts, None, 14., 450., Color::white());
        for text in ["abc", "İstanbul", "office", "e\u{301}X", "אבג"] {
            let metrics = fonts.ctx.measure_text(0., 0., text, &p).unwrap();
            let map = LineMap::new(text, &metrics);
            for (i, g) in unicode_segmentation::UnicodeSegmentation::grapheme_indices(text, true) {
                let end = i + g.len();
                let center = map.caret(i).midpoint(map.caret(end));
                assert!([i, end].contains(&map.hit(center)), "{text} at {i}");
                assert_eq!(map.highlight(i..end).len(), 1);
            }
        }
    }

    #[test]
    fn layout_cache_invalidates_and_rtl_boundaries_reverse() {
        let fonts = Fonts::default();
        let mut style = TextStyle::default();
        let p = style.paint(&fonts, None, 14., 450., Color::white());
        let a = style.lines(&fonts, "ab cd", &p, Some(100.));
        assert!(Rc::ptr_eq(
            &a,
            &style.lines(&fonts, "ab cd", &p, Some(100.))
        ));
        style.set("letter-spacing", "1px").unwrap();
        assert!(!Rc::ptr_eq(
            &a,
            &style.lines(&fonts, "ab cd", &p, Some(100.))
        ));
        let txt = "אבג";
        let metrics = fonts.ctx.measure_text(0., 0., txt, &p).unwrap();
        let m = LineMap::new(txt, &metrics);
        assert_eq!(m.hit(-1.), txt.len());
        assert_eq!(m.hit(10000.), 0);
        assert!(m.caret(0) > m.caret(txt.len()));
        assert_eq!(m.highlight(0..txt.len()).len(), 1);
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
