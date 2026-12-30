//! Edit the same paragraph runs used by retained layout, drawing and hit tests.
use super::*;
use crate::{application::History, ui::Ui};
use std::fmt::Write;

impl PartialEq for Paragraph {
    fn eq(&self, other: &Self) -> bool {
        self.text == other.text && self.spans == other.spans
    }
}
impl Paragraph {
    pub(crate) fn caret_rect(&self, fonts: &Fonts, s: &Style, r: Rect, byte: usize) -> Rect {
        let layout = self.layout(fonts, s, Some(r.w));
        let mut top = layout.top(r);
        let mut end = None;
        for line in &layout.lines {
            let mut x = line.left(r, s.align);
            if line.runs.is_empty() && byte == line.start {
                return Rect::new(x, top, 1.5, line.h);
            }
            for run in &line.runs {
                if (run.range.start..=run.range.end).contains(&byte) {
                    let n = byte - run.range.start;
                    let dx = run.map.as_ref().map_or_else(
                        || {
                            if (n == 0) ^ run.level.is_rtl() {
                                0.
                            } else {
                                run.w
                            }
                        },
                        |m| m.caret(n),
                    );
                    let caret = Rect::new(x + dx, top, 1.5, line.h);
                    if byte < run.range.end {
                        return caret;
                    }
                    end = Some(caret);
                }
                x += run.w;
            }
            top += line.h;
        }
        end.unwrap_or_else(|| {
            let line = Line::new(0, s.text.leading(s.size));
            Rect::new(
                line.left(r, s.align),
                r.y + (r.h - line.h).max(0.) * 0.5,
                1.5,
                line.h,
            )
        })
    }
    fn append_range(&mut self, other: &Self, range: Range<usize>) {
        for run in &other.spans {
            let start = range.start.max(run.range.start);
            let end = range.end.min(run.range.end);
            if start >= end {
                continue;
            }
            let text = &other.text[start..end];
            if run.image.is_none()
                && let Some(last) = self.spans.last_mut()
                && last.image.is_none()
                && last.style == run.style
            {
                self.text.push_str(text);
                last.range.end = self.text.len();
            } else {
                self.push_text(text, run.style.clone());
                self.spans.last_mut().unwrap().image = run.image.clone();
            }
        }
    }
    /// Portable formatting for the HTML clipboard flavor. Do not expose
    /// application-private image paths or interpret link IDs as external URLs.
    pub fn clipboard_html(&self) -> String {
        let mut out = String::from("<div style=\"white-space:pre-wrap\">");
        for span in &self.spans {
            let style = &span.style;
            out.push_str("<span style=\"");
            if let Some(size) = style.size {
                write!(out, "font-size:{size}px;").unwrap();
            }
            if let Some(weight) = style.weight {
                write!(out, "font-weight:{weight};").unwrap();
            }
            if let Some(true) = style.italic {
                out.push_str("font-style:italic;");
            }
            if let Some(true) = style.underline {
                out.push_str("text-decoration:underline;");
            }
            if let Some(color) = style.color {
                let [r, g, b] = [color.r, color.g, color.b].map(|x| (255. * x).round() as u8);
                write!(out, "color:rgba({r},{g},{b},{});", color.a.clamp(0., 1.)).unwrap();
            }
            out.push_str("\">");
            for c in self.text[span.range.clone()].chars() {
                match c {
                    '&' => out.push_str("&amp;"),
                    '<' => out.push_str("&lt;"),
                    '>' => out.push_str("&gt;"),
                    _ => out.push(c),
                }
            }
            out.push_str("</span>");
        }
        out.push_str("</div>");
        out
    }
    /// The caller keeps its clipboard handle alive and chooses when to write.
    #[cfg(not(any(target_arch = "wasm32", target_os = "ios", target_os = "android")))]
    pub fn copy_to_clipboard(
        &self,
        clipboard: &mut arboard::Clipboard,
    ) -> Result<(), arboard::Error> {
        clipboard.set_html(self.clipboard_html(), Some(self.text.clone()))
    }
}

/// Bounded snapshot history for a styled text leaf. Pass a logical range
/// from Ui::selection_range or a collapsed byte range to insert at a caret.
/// Mount after editing. Selection and native input stay under host control.
pub struct RichEditor {
    history: History<Paragraph>,
}
impl RichEditor {
    pub fn new(paragraph: Paragraph, history_limit: usize) -> Result<Self, String> {
        paragraph.validate()?;
        Ok(Self {
            history: History::new(paragraph, history_limit),
        })
    }
    pub fn paragraph(&self) -> &Paragraph {
        self.history.current()
    }
    pub fn mount(&self, ui: &mut Ui, id: &str) -> Result<(), String> {
        ui.set_paragraph(id, self.paragraph().clone())
    }
    fn check(&self, r: &Range<usize>) -> Result<(), String> {
        let text = self.paragraph().text();
        if r.start > r.end
            || [r.start, r.end]
                .iter()
                .any(|&p| p != text.len() && !text.grapheme_indices(true).any(|(i, _)| i == p))
        {
            return Err("invalid rich text selection".into());
        }
        Ok(())
    }
    /// The returned fragment is a lossless in-app clipboard payload.
    pub fn copy(&self, r: Range<usize>) -> Result<Paragraph, String> {
        self.check(&r)?;
        let mut clip = Paragraph::new();
        clip.append_range(self.paragraph(), r);
        Ok(clip)
    }
    /// Type into a paragraph using the surrounding text's formatting.
    /// Image replacement metadata stays attached only to the original image.
    pub fn type_text(&mut self, r: Range<usize>, text: &str) -> Result<bool, String> {
        self.check(&r)?;
        let style = self.typing_style(&r);
        let mut inserted = Paragraph::new();
        inserted.push_text(text, style);
        self.replace(r, &inserted)
    }
    fn typing_style(&self, r: &Range<usize>) -> SpanStyle {
        let at = if r.is_empty() {
            r.start.saturating_sub(1)
        } else {
            r.start
        };
        self.paragraph()
            .spans
            .iter()
            .find(|run| run.range.contains(&at) && run.image.is_none())
            .map(|run| run.style.clone())
            .unwrap_or_default()
    }
    /// Preview IME replacement without changing text or undo history. The
    /// cursor uses draft-relative UTF-8 byte offsets. Return absolute offsets
    /// suitable for the preview. Drop the result to cancel or call type_text
    /// once with the final commit string and the same selection.
    pub fn preedit(
        &self,
        range: Range<usize>,
        draft: &str,
        cursor: Option<Range<usize>>,
    ) -> Result<(Paragraph, Option<Range<usize>>), String> {
        self.check(&range)?;
        if let Some(r) = &cursor
            && (r.start > r.end
                || [r.start, r.end].into_iter().any(|i| {
                    i != draft.len() && !draft.grapheme_indices(true).any(|(at, _)| at == i)
                }))
        {
            return Err("invalid composition cursor".into());
        }
        let mut style = self.typing_style(&range);
        style.underline = Some(true);
        let mut preview = Paragraph::new();
        preview.append_range(self.paragraph(), 0..range.start);
        if !draft.is_empty() {
            preview.push_text(draft, style);
        }
        preview.append_range(self.paragraph(), range.end..self.paragraph().text().len());
        preview.validate()?;
        Ok((
            preview,
            cursor.map(|r| r.start + range.start..r.end + range.start),
        ))
    }
    /// An empty fragment deletes the range. Validation precedes history changes.
    pub fn replace(&mut self, r: Range<usize>, fragment: &Paragraph) -> Result<bool, String> {
        self.check(&r)?;
        fragment.validate()?;
        if r.is_empty() && fragment.text().is_empty() {
            return Ok(false);
        }
        let source = self.paragraph();
        let mut next = Paragraph::new();
        next.append_range(source, 0..r.start);
        next.append_range(fragment, 0..fragment.text.len());
        next.append_range(source, r.end..source.text.len());
        next.validate()?;
        Ok(self.history.push(next))
    }
    pub fn format(
        &mut self,
        r: Range<usize>,
        mut edit: impl FnMut(&mut SpanStyle),
    ) -> Result<bool, String> {
        let mut clip = self.copy(r.clone())?;
        for span in &mut clip.spans {
            edit(&mut span.style);
        }
        self.replace(r, &clip)
    }
    pub fn undo(&mut self) -> bool {
        self.history.undo()
    }
    pub fn redo(&mut self) -> bool {
        self.history.redo()
    }
}
#[test]
fn rich_selection_round_trip_is_grapheme_safe_and_undoable() {
    let mut p = Paragraph::new();
    p.push_text("e\u{301} & <ok>", SpanStyle::default())
        .push_image("private", 18., 18.);
    let mut edit = RichEditor::new(p, 8).unwrap();
    let mut ui = Ui::parse("<Text id='a'/>", "Text{font-size:14px}").unwrap();
    edit.mount(&mut ui, "a").unwrap();
    ui.try_layout(400., 120.).unwrap();
    assert!(ui.select_text("a", 3, 0));
    let range = ui.selection_range("a").unwrap();
    assert!(
        edit.format(range.clone(), |s| {
            s.weight = Some(800.);
            s.link = Some("id".into());
        })
        .unwrap()
    );
    assert!(edit.format(0..1, |s| s.italic = Some(true)).is_err());
    assert!(edit.format(range.clone(), |s| s.size = Some(-1.)).is_err());
    let html = edit.paragraph().clipboard_html();
    assert!(
        html.contains("font-weight:800")
            && html.contains("&amp; &lt;ok&gt;")
            && !html.contains("private")
    );
    let clip = edit.copy(range).unwrap();
    let end = edit.paragraph().text.len();
    assert!(edit.replace(end..end, &clip).unwrap());
    edit.mount(&mut ui, "a").unwrap();
    ui.try_layout(400., 120.).unwrap();
    assert_eq!(ui.link_at(1., 60.), Some("id"));
    assert!(edit.paragraph().has_images());
    assert_eq!(
        edit.paragraph().spans.last().unwrap().style.link.as_deref(),
        Some("id")
    );
    assert!(edit.undo());
    assert_eq!(edit.paragraph().text.len(), end);
    assert!(edit.undo());
    assert!(edit.paragraph().spans[0].style.weight.is_none());
    assert!(edit.redo());
}

impl RichEditor {
    /// Replace multiple disjoint ranges in original byte coordinates as one undo step.
    pub fn replace_many(&mut self, edits: &[(Range<usize>, Paragraph)]) -> Result<bool, String> {
        let mut cursor = 0;
        let mut next = Paragraph::new();
        for (range, fragment) in edits {
            self.check(range)?;
            fragment.validate()?;
            if range.start < cursor {
                return Err("ranges must be disjoint and ordered".into());
            }
            next.append_range(self.paragraph(), cursor..range.start);
            next.append_range(fragment, 0..fragment.text.len());
            cursor = range.end;
        }
        if edits.is_empty() {
            return Ok(false);
        }
        next.append_range(self.paragraph(), cursor..self.paragraph().text.len());
        next.validate()?;
        Ok(self.history.push(next))
    }
}
#[test]
fn rich_batch_is_atomic() {
    let mut p = Paragraph::new();
    p.push_text("aπc", SpanStyle::default());
    let mut e = RichEditor::new(p, 8).unwrap();
    assert!(
        e.replace_many(&[(0..1, Paragraph::new()), (2..3, Paragraph::new())])
            .is_err()
    );
    assert_eq!(e.paragraph().text(), "aπc");
    assert!(
        e.replace_many(&[(0..1, Paragraph::new()), (3..4, Paragraph::new())])
            .unwrap()
    );
    assert_eq!(e.paragraph().text(), "π");
    assert!(e.undo());
    assert_eq!(e.paragraph().text(), "aπc");
}

#[test]
fn preedit_is_transient_and_commit_is_one_undo_step() {
    let mut p = Paragraph::new();
    p.push_text("αX", SpanStyle::default());
    let mut editor = RichEditor::new(p, 4).unwrap();
    assert!(editor.preedit(2..3, "e\u{301}", Some(1..2)).is_err());
    let (preview, cursor) = editor.preedit(2..3, "日本", Some(0..3)).unwrap();
    assert_eq!(preview.text(), "α日本");
    assert_eq!(cursor, Some(2..5));
    assert_eq!(editor.paragraph().text(), "αX");
    assert!(!editor.undo());
    editor.type_text(2..3, "日").unwrap();
    assert!(editor.undo());
    assert_eq!(editor.paragraph().text(), "αX");
}
