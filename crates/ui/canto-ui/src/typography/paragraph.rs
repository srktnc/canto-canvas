//! Inline content shares one source string and one measured layout for painting and picking.
use super::*;
use unicode_bidi::{Level, ParagraphBidiInfo};

/// Overrides for a run. Absent values inherit the Text element's CSS.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct SpanStyle {
    pub size: Option<f32>,
    pub weight: Option<f32>,
    pub color: Option<Color>,
    pub italic: Option<bool>,
    pub underline: Option<bool>,
    /// Family names in priority order, without CSS quotes.
    pub families: Vec<String>,
    /// Application-defined identifier, returned by Ui::link_at. Never opened automatically.
    pub link: Option<String>,
}

#[derive(Clone, PartialEq)]
struct Span {
    range: Range<usize>,
    style: SpanStyle,
    image: Option<(String, f32, f32)>,
}

/// A rich paragraph. Text and images are appended in logical order.
/// Adjacent spans must meet at extended grapheme boundaries.
#[derive(Default, Clone)]
pub struct Paragraph {
    pub(crate) text: String,
    spans: Vec<Span>,
    cache: RefCell<Option<Rc<Layout>>>,
}

mod editing;
pub use editing::RichEditor;

impl Paragraph {
    pub fn new() -> Self {
        Self::default()
    }
    pub fn text(&self) -> &str {
        &self.text
    }
    pub fn push_text(&mut self, text: &str, style: SpanStyle) -> &mut Self {
        if !text.is_empty() {
            self.cache.get_mut().take();
            let start = self.text.len();
            self.text.push_str(text);
            self.spans.push(Span {
                range: start..self.text.len(),
                style,
                image: None,
            });
        }
        self
    }
    /// Inline images use U+FFFC in the selection string.
    pub fn push_image(&mut self, name: &str, width: f32, height: f32) -> &mut Self {
        self.push_text("\u{fffc}", SpanStyle::default());
        self.spans.last_mut().unwrap().image = Some((name.into(), width, height));
        self
    }
    /// Paint one emoji cluster using an application image, preserving its Unicode
    /// sequence for copy. Missing images fall back to the paragraph's fonts.
    pub fn push_emoji(&mut self, emoji: &str, name: &str, size: f32) -> Result<&mut Self, String> {
        if emoji.graphemes(true).count() != 1 || emoji.contains(['\n', '\r']) {
            return Err("expected one emoji grapheme".into());
        }
        self.push_text(
            emoji,
            SpanStyle {
                size: Some(size),
                ..Default::default()
            },
        );
        self.spans.last_mut().unwrap().image = Some((name.into(), size, size));
        Ok(self)
    }
    pub(crate) fn has_images(&self) -> bool {
        self.spans.iter().any(|s| s.image.is_some())
    }
    pub(crate) fn validate(&self) -> Result<(), String> {
        let mut stops = self.text.grapheme_indices(true).map(|(i, _)| i);
        for span in &self.spans {
            if !stops.any(|i| i == span.range.start) {
                return Err("inline span splits a grapheme".into());
            }
            if span.style.size.is_some_and(|n| !n.is_finite() || n <= 0.)
                || span
                    .style
                    .weight
                    .is_some_and(|n| !(1. ..=1000.).contains(&n))
                || span.image.as_ref().is_some_and(|(name, w, h)| {
                    name.is_empty() || !w.is_finite() || !h.is_finite() || *w <= 0. || *h <= 0.
                })
            {
                return Err("invalid inline size, weight or image".into());
            }
        }
        Ok(())
    }
    pub(crate) fn invalidate(&self) {
        self.cache.borrow_mut().take();
    }
    fn layout(&self, fonts: &Fonts, s: &Style, width: Option<f32>) -> Rc<Layout> {
        if let Some(l) = self.cache.borrow().as_ref()
            && l.width == width
            && l.revision == fonts.revision
        {
            return l.clone();
        }
        let mut layout = Layout {
            revision: fonts.revision,
            width,
            ..Default::default()
        };
        let limit = width.filter(|_| s.text.wrap).unwrap_or(f32::INFINITY);
        let mut line = Line::new(0, s.text.leading(s.size));
        let bidi = unicode_bidi::BidiInfo::new(&self.text, None);
        for (index, span) in self.spans.iter().enumerate() {
            let style = RunStyle::new(s, &span.style);
            let paint = style.paint(fonts, None);
            let source = &self.text[span.range.clone()];
            let levels = &bidi.levels[span.range.clone()];
            for (part, emoji) in mixed::parts(source, levels) {
                for (offset, word) in source[part.clone()].split_word_bound_indices() {
                    let start = span.range.start + part.start + offset;
                    if matches!(word, "\n" | "\r" | "\r\n") {
                        layout.push(line);
                        line = Line::new(start + word.len(), s.text.leading(s.size));
                        continue;
                    }
                    let mut cursor = start;
                    let end = start + word.len();
                    let (width, h) = match &span.image {
                        Some((_, w, h)) => (*w, *h),
                        None if emoji.is_some() => (
                            style.size + paint.letter_spacing(),
                            style.text.leading(style.size),
                        ),
                        None => (
                            fonts.text_width(word, &paint),
                            style.text.leading(style.size),
                        ),
                    };
                    if !line.runs.is_empty() && line.w + width > limit {
                        layout.push(line);
                        line = Line::new(cursor, s.text.leading(s.size));
                    }
                    while cursor < end {
                        let (mut stop, mut w) = (end, width);
                        if width > limit && span.image.is_none() && emoji.is_none() {
                            // Scan this fragment only. Re-shaping the entire remaining
                            // suffix on each narrow line is quadratic in the word length.
                            stop = cursor;
                            for g in self.text[cursor..end].graphemes(true) {
                                let next = stop + g.len();
                                let advance = fonts.text_width(&self.text[cursor..next], &paint);
                                if stop > cursor && advance > limit {
                                    break;
                                }
                                stop = next;
                                w = advance;
                            }
                        }
                        let part = &self.text[cursor..stop];
                        let map = if span.image.is_some() || emoji.is_some() {
                            None
                        } else {
                            fonts.ctx.measure_text(0., 0., part, &paint).ok().map(|m| {
                                LineMap::directional(part, &m, bidi.levels[cursor].is_rtl())
                            })
                        };
                        line.runs.push(Run {
                            index,
                            emoji,
                            range: cursor..stop,
                            w,
                            h,
                            map,
                            level: bidi.levels[cursor],
                        });
                        line.w += w;
                        line.h = line.h.max(h);
                        cursor = stop;
                        if cursor < end {
                            layout.push(line);
                            line = Line::new(cursor, s.text.leading(s.size));
                        }
                    }
                }
            }
            layout.styles.push(style);
        }
        if !self.spans.is_empty() {
            layout.push(line);
        }
        let layout = Rc::new(layout);
        if self.text.len() <= 16384 {
            self.cache.replace(Some(layout.clone()));
        }
        layout
    }
    pub(crate) fn measure(&self, fonts: &Fonts, s: &Style, width: Option<f32>) -> (f32, f32) {
        let layout = self.layout(fonts, s, width);
        (layout.w.ceil(), layout.h.ceil())
    }
    pub(crate) fn hit(
        &self,
        fonts: &Fonts,
        s: &Style,
        r: Rect,
        x: f32,
        y: f32,
    ) -> (usize, Option<&str>) {
        let layout = self.layout(fonts, s, Some(r.w));
        let mut top = layout.top(r);
        for (i, line) in layout.lines.iter().enumerate() {
            let bottom = top + line.h;
            if y < bottom || i + 1 == layout.lines.len() {
                let mut left = line.left(r, s.align);
                for (j, run) in line.runs.iter().enumerate() {
                    if x < left + run.w || j + 1 == line.runs.len() {
                        let offset = run.map.as_ref().map_or_else(
                            || {
                                if (x < left + run.w * 0.5) ^ run.level.is_rtl() {
                                    0
                                } else {
                                    run.range.len()
                                }
                            },
                            |m| m.hit(x - left),
                        );
                        let link =
                            self.spans[run.index].style.link.as_deref().filter(|_| {
                                x >= left && x < left + run.w && y >= top && y < bottom
                            });
                        return (run.range.start + offset, link);
                    }
                    left += run.w;
                }
                return (line.start, None);
            }
            top = bottom;
        }
        (0, None)
    }
    pub(crate) fn draw(
        &self,
        fonts: &Fonts,
        c: &mut Canvas,
        r: Rect,
        s: &Style,
        selection: Option<Range<usize>>,
    ) {
        let layout = self.layout(fonts, s, Some(r.w));
        let mut y = layout.top(r);
        let paints: Vec<_> = layout
            .styles
            .iter()
            .map(|style| style.paint(fonts, Some(c)))
            .collect();
        for line in &layout.lines {
            let mut x = line.left(r, s.align);
            for run in &line.runs {
                let b = Rect::new(x, y + (line.h - run.h) * 0.5, run.w, run.h);
                let span = &self.spans[run.index];
                if let Some((name, _, _)) = &span.image
                    && let Some(id) = c.image(name)
                {
                    c.rect(b, 0., &Paint::image(id, b.x, b.y, b.w, b.h, 0., 1.));
                } else if run
                    .emoji
                    .and_then(|id| {
                        let style = &layout.styles[run.index];
                        emoji::draw(c, id, b, style.size, style.color.a)
                    })
                    .is_none()
                {
                    let text = &self.text[run.range.clone()];
                    let p = &paints[run.index];
                    s.decoration.text_shadows(c, b, text, p, Align::Left);
                    c.text(b, text, p.clone(), Align::Left);
                }
                if let Some(sel) = &selection
                    && s.text.selectable
                    && !sel.is_empty()
                    && sel.start < run.range.end
                    && sel.end > run.range.start
                {
                    let marks = run.map.as_ref().map_or_else(
                        || vec![(0., run.w)],
                        |m| {
                            m.highlight(
                                sel.start.saturating_sub(run.range.start)
                                    ..sel.end - run.range.start,
                            )
                        },
                    );
                    for (dx, w) in marks {
                        c.rect(
                            Rect::new(x + dx, y, w, line.h),
                            0.,
                            &Paint::color(Color::rgba(107, 135, 255, 115)),
                        );
                    }
                }
                x += run.w;
            }
            y += line.h;
        }
    }
}

struct RunStyle {
    text: TextStyle,
    color: Color,
    size: f32,
    weight: f32,
}
impl RunStyle {
    fn new(s: &Style, span: &SpanStyle) -> Self {
        let mut text = s.text.inherit();
        if !span.families.is_empty() {
            text.families = span
                .families
                .iter()
                .map(|n| n.trim().to_lowercase())
                .collect();
        }
        if let Some(v) = span.italic {
            text.italic = v
        }
        if let Some(v) = span.underline {
            text.decorate.underline = v
        }
        text.decoration = Default::default();
        Self {
            text,
            color: span.color.unwrap_or(s.color),
            size: span.size.unwrap_or(s.size),
            weight: span.weight.unwrap_or(s.weight),
        }
    }
    fn paint(&self, fonts: &Fonts, c: Option<&mut Canvas>) -> Paint {
        self.text
            .paint(fonts, c, self.size, self.weight, self.color)
    }
}
#[derive(Default)]
struct Layout {
    width: Option<f32>,
    revision: u64,
    w: f32,
    h: f32,
    lines: Vec<Line>,
    styles: Vec<RunStyle>,
}
impl Layout {
    fn push(&mut self, mut line: Line) {
        self.w = self.w.max(line.w);
        self.h += line.h;
        if line.runs.iter().any(|r| r.level.is_rtl()) {
            let levels: Vec<_> = line.runs.iter().map(|r| r.level).collect();
            let mut logical: Vec<_> = line.runs.into_iter().map(Some).collect();
            line.runs = ParagraphBidiInfo::reorder_visual(&levels)
                .into_iter()
                .map(|i| logical[i].take().unwrap())
                .collect();
        }
        self.lines.push(line);
    }
    fn top(&self, r: Rect) -> f32 {
        r.y + (r.h - self.h).max(0.) * 0.5
    }
}
struct Line {
    start: usize,
    w: f32,
    h: f32,
    runs: Vec<Run>,
}
impl Line {
    fn new(start: usize, h: f32) -> Self {
        Self {
            start,
            w: 0.,
            h,
            runs: vec![],
        }
    }
    fn left(&self, r: Rect, align: Align) -> f32 {
        r.x + match align {
            Align::Left => 0.,
            Align::Center => (r.w - self.w) * 0.5,
            Align::Right => r.w - self.w,
        }
    }
}
struct Run {
    emoji: Option<rustybuzz::ttf_parser::GlyphId>,
    index: usize,
    range: Range<usize>,
    w: f32,
    h: f32,
    map: Option<LineMap>,
    level: Level,
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn cached_runs_follow_width_and_registered_fonts() {
        let mut fonts = Fonts::default();
        let s = Style::default();
        let mut p = Paragraph::new();
        p.push_text(
            "Hello",
            SpanStyle {
                families: vec!["custom".into()],
                ..Default::default()
            },
        );
        let previous = p.layout(&fonts, &s, Some(100.));
        assert!(Rc::ptr_eq(&previous, &p.layout(&fonts, &s, Some(100.))));
        assert!(!Rc::ptr_eq(&previous, &p.layout(&fonts, &s, Some(90.))));
        let before = p.layout(&fonts, &s, Some(100.));
        fonts.register("Custom", canto_paint::SERIF_FONT).unwrap();
        let after = p.layout(&fonts, &s, Some(100.));
        assert!(!Rc::ptr_eq(&before, &after));
        assert_ne!(before.w, after.w);
        assert_eq!(fonts.fallback, ["custom"]);
    }
    #[test]
    fn mixed_word_and_neutral_links_follow_paragraph_direction() {
        let fonts = Fonts::default();
        let s = Style::default();
        let mut p = Paragraph::new();
        p.push_text("אבabc", Default::default())
            .push_text(
                " ",
                SpanStyle {
                    link: Some("gap".into()),
                    ..Default::default()
                },
            )
            .push_text("גד", Default::default());
        let layout = p.layout(&fonts, &s, None);
        let runs = &layout.lines[0].runs;
        assert_eq!(
            runs.iter().map(|r| r.range.clone()).collect::<Vec<_>>(),
            [8..12, 7..8, 4..7, 0..4]
        );
        let r = Rect::new(0., 0., layout.w, layout.h);
        let x = runs[0].w + runs[1].w * 0.2;
        assert_eq!(p.hit(&fonts, &s, r, x, 1.), (8, Some("gap")));
    }

    #[test]
    fn visual_order_and_atomic_wrapping_preserve_source_offsets() {
        let fonts = Fonts::default();
        let s = Style::default();
        let mut p = Paragraph::new();
        p.push_text("אב", Default::default())
            .push_text("גד", Default::default());
        let layout = p.layout(&fonts, &s, None);
        assert_eq!(layout.lines[0].runs[0].range, 4..8);
        let mut p = Paragraph::new();
        p.push_text("e\u{301}z\n", Default::default());
        let layout = p.layout(&fonts, &s, Some(0.));
        assert_eq!(layout.lines.len(), 3);
        assert_eq!(layout.lines[0].runs[0].range, 0..3);
        assert_eq!(layout.lines[2].start, 5);
    }
}
