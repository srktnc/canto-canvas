//! Unicode document model. Public positions are UTF-8 byte offsets.
use std::{collections::VecDeque, ops::Range};
use unicode_segmentation::UnicodeSegmentation;
mod pieces;
use pieces::Pieces;

#[derive(Clone, Copy, Default)]
struct Selection {
    anchor: usize,
    caret: usize,
}
struct Change {
    before_extra: Vec<Selection>,
    after_extra: Vec<Selection>,
    before: Selection,
    after: Selection,
    at: usize,
    removed: String,
    inserted: String,
}

impl Change {
    fn bytes(&self) -> usize {
        self.removed.len()
            + self.inserted.len()
            + (self.before_extra.len() + self.after_extra.len()) * std::mem::size_of::<Selection>()
    }
}

/// Indexed text with multi-caret editing and a bounded, delta-based undo log.
pub struct Document {
    text: String,
    starts: Vec<usize>,
    pieces: Option<Box<Pieces>>,
    selection: Selection,
    extra: Vec<Selection>,
    undo: VecDeque<Change>,
    undo_bytes: usize,
    redo: Vec<Change>,
    multiline: bool,
    revision: u64,
}
fn normalize(s: &str, multiline: bool) -> String {
    let v = s.replace("\r\n", "\n").replace('\r', "\n");
    if multiline { v } else { v.replace('\n', " ") }
}

impl Document {
    pub fn new(text: &str, multiline: bool) -> Self {
        let mut text = normalize(text, multiline);
        let pieces = Self::promote(&mut text);
        let starts = std::iter::once(0)
            .chain(text.match_indices('\n').map(|(i, _)| i + 1))
            .collect();
        Self {
            text,
            starts,
            pieces,
            selection: Selection::default(),
            extra: vec![],
            undo: VecDeque::new(),
            undo_bytes: 0,
            redo: vec![],
            multiline,
            revision: 0,
        }
    }
    // Keep small documents and single-line fields contiguous. Promotion
    // is one-way to avoid oscillating at the size threshold.
    fn promote(text: &mut String) -> Option<Box<Pieces>> {
        (text.len() >= 128 * 1024 && text.contains('\n'))
            .then(|| Box::new(Pieces::new(std::mem::take(text))))
    }
    /// Materializes a contiguous snapshot on first whole-document access
    /// after an edit. Use line() or len_bytes() for viewport work.
    pub fn text(&self) -> &str {
        self.pieces.as_ref().map_or(&self.text, |p| p.text())
    }
    pub fn len_bytes(&self) -> usize {
        self.pieces.as_ref().map_or(self.text.len(), |p| p.len())
    }
    fn slice(&self, r: Range<usize>) -> &str {
        if let Some(p) = &self.pieces {
            p.slice(r)
        } else {
            &self.text[r]
        }
    }
    /// Append a UTF-8 byte range without materializing the complete document.
    /// Invalid or split-codepoint boundaries leave the destination unchanged.
    pub fn append_range(&self, range: Range<usize>, dest: &mut String) -> bool {
        if range.start > range.end || range.end > self.len_bytes() {
            return false;
        }
        let Some(p) = &self.pieces else {
            if let Some(s) = self.text.get(range) {
                dest.push_str(s);
                return true;
            }
            return false;
        };
        let first = p.row_at(range.start);
        let last = p.row_at(range.end);
        let a = range.start - p.range(first).start;
        let b = range.end - p.range(last).start;
        if !p.line(first).is_char_boundary(a) || !p.line(last).is_char_boundary(b) {
            return false;
        }
        dest.reserve(range.len());
        for row in first..=last {
            let s = p.line(row);
            if row != first {
                dest.push('\n');
            }
            let lo = if row == first { a } else { 0 };
            let hi = if row == last { b } else { s.len() };
            dest.push_str(&s[lo..hi]);
        }
        true
    }

    pub fn revision(&self) -> u64 {
        self.revision
    }
    pub fn line_count(&self) -> usize {
        self.pieces.as_ref().map_or(self.starts.len(), |p| p.rows())
    }
    pub fn line(&self, row: usize) -> &str {
        if let Some(p) = &self.pieces {
            return p.line(row);
        }
        &self.text[self.line_range(row)]
    }
    pub fn line_range(&self, row: usize) -> Range<usize> {
        if let Some(p) = &self.pieces {
            return p.range(row);
        }
        self.starts[row]..self.starts.get(row + 1).map_or(self.text.len(), |i| i - 1)
    }
    /// Whether newlines are preserved on input.
    pub fn is_multiline(&self) -> bool {
        self.multiline
    }
    /// Zero-based row containing a byte offset. Offsets beyond the end map to the last row.
    pub fn row_at(&self, pos: usize) -> usize {
        if let Some(p) = &self.pieces {
            return p.row_at(pos);
        }
        self.starts.partition_point(|i| *i <= pos) - 1
    }
    pub fn caret(&self) -> usize {
        self.selection.caret
    }
    pub fn row(&self) -> usize {
        self.row_at(self.caret())
    }
    pub fn column(&self) -> usize {
        self.slice(self.line_range(self.row()).start..self.caret())
            .graphemes(true)
            .count()
    }
    pub fn selection(&self) -> Range<usize> {
        self.selection.range()
    }
    pub fn selected_text(&self) -> &str {
        self.slice(self.selection())
    }
    pub fn select_all(&mut self) {
        self.extra.clear();
        self.selection = Selection {
            anchor: 0,
            caret: self.len_bytes(),
        }
    }
    fn snap(&self, index: usize) -> usize {
        let index = index.min(self.len_bytes());
        if index == 0 || index == self.len_bytes() {
            return index;
        }
        if self.pieces.is_some() {
            let row = self.row_at(index);
            let start = self.line_range(row).start;
            return start + Self::snap_in(self.line(row), index - start);
        }
        Self::snap_in(&self.text, index)
    }
    fn snap_in(text: &str, index: usize) -> usize {
        let b = text.as_bytes();
        if index == 0 || index == b.len() || (b[index].is_ascii() && b[index - 1].is_ascii()) {
            return index;
        }
        // Query the requested offset with full Unicode context instead of
        // segmenting the line prefix on every match.
        let offset = text.ceil_char_boundary(index);
        let mut cursor = unicode_segmentation::GraphemeCursor::new(offset, b.len(), true);
        if cursor.is_boundary(text, 0).expect("full line") {
            offset
        } else {
            cursor
                .next_boundary(text, 0)
                .expect("full line")
                .unwrap_or(b.len())
        }
    }
    pub fn move_to(&mut self, pos: usize, extend: bool) {
        self.extra.clear();
        let pos = self.snap(pos);
        if !extend {
            self.selection.anchor = pos
        }
        self.selection.caret = pos;
    }
    pub fn move_vertical(&mut self, delta: isize, extend: bool) {
        let row = self
            .row()
            .saturating_add_signed(delta)
            .min(self.line_count() - 1);
        let line = self.line(row);
        let column = line
            .grapheme_indices(true)
            .nth(self.column())
            .map_or(line.len(), |(i, _)| i);
        self.move_to(self.line_range(row).start + column, extend);
    }
    fn neighbor(&self, caret: usize, forward: bool) -> usize {
        // Flat documents can segment at the byte offset directly. Only
        // the piece table needs a lookup to borrow the local line.
        let (line, start) = if let Some(p) = &self.pieces {
            let row = p.row_at(caret);
            (p.line(row), p.range(row).start)
        } else {
            (self.text.as_str(), 0)
        };
        let at = caret - start;
        if forward {
            if at == line.len() {
                return (caret + 1).min(self.len_bytes());
            }
            line[at..]
                .graphemes(true)
                .next()
                .map_or(caret, |g| caret + g.len())
        } else {
            if at == 0 {
                return caret.saturating_sub(1);
            }
            line[..at]
                .grapheme_indices(true)
                .next_back()
                .map_or(caret, |(i, _)| start + i)
        }
    }
    /// Move to the next word end or previous word start, skipping whitespace.
    /// Unicode word boundaries keep joined emoji and combining marks together.
    pub fn move_word(&mut self, forward: bool, extend: bool) {
        let caret = self.caret();
        let target = if forward {
            self.text()[caret..]
                .split_word_bound_indices()
                .find(|(_, part)| !part.trim().is_empty())
                .map_or(self.len_bytes(), |(i, part)| caret + i + part.len())
        } else {
            self.text()[..caret]
                .split_word_bound_indices()
                .rev()
                .find(|(_, part)| !part.trim().is_empty())
                .map_or(0, |(i, _)| i)
        };
        self.move_to(target, extend);
    }
    pub fn move_horizontal(&mut self, forward: bool, extend: bool) {
        let range = self.selection();
        let pos = if extend || range.is_empty() {
            self.neighbor(self.caret(), forward)
        } else if forward {
            range.end
        } else {
            range.start
        };
        self.move_to(pos, extend)
    }
    pub fn delete(&mut self, forward: bool) {
        if !self.extra.is_empty() {
            return self.delete_many(forward);
        }
        let mut range = self.selection();
        if range.is_empty() {
            if forward {
                range.end = self.neighbor(self.caret(), true)
            } else {
                range.start = self.neighbor(self.caret(), false)
            }
        }
        self.replace(range, "");
    }
    /// Apply an external edit at exact UTF-8 grapheme boundaries. Undo restores
    /// the previous primary and secondary selections, even outside this range.
    pub fn replace_range(&mut self, range: Range<usize>, input: &str) -> Result<(), String> {
        if range.start > range.end
            || range.end > self.len_bytes()
            || self.snap(range.start) != range.start
            || self.snap(range.end) != range.end
        {
            return Err("invalid document edit range".into());
        }
        let value = normalize(input, self.multiline);
        if self.slice(range.clone()) != value {
            self.replace(range, &value);
        }
        Ok(())
    }
    pub fn insert(&mut self, input: &str) {
        let input = normalize(input, self.multiline);
        if self.extra.is_empty() {
            self.replace(self.selection(), &input)
        } else {
            let ranges = self.selections().collect();
            self.edit_many(ranges, &input, true)
        }
    }
    fn splice(&mut self, range: Range<usize>, s: &str) {
        if let Some(p) = self.pieces.as_mut() {
            p.splice(range, s);
            self.revision = self.revision.wrapping_add(1);
            return;
        }
        // Only scan inserted bytes. Offsets after the replacement shift together.
        let first = self.row_at(range.start) + 1;
        let end = self.row_at(range.end) + 1;
        for offset in &mut self.starts[end..] {
            *offset = *offset - range.len() + s.len();
        }
        self.starts.splice(
            first..end,
            s.match_indices('\n').map(|(i, _)| range.start + i + 1),
        );
        self.text.replace_range(range, s);
        if self.multiline
            && self.starts.len() > 1
            && let Some(p) = Self::promote(&mut self.text)
        {
            self.pieces = Some(p);
            self.starts = Vec::new();
        }
        self.revision = self.revision.wrapping_add(1);
    }
    fn replace(&mut self, range: Range<usize>, s: &str) {
        self.transact(range, s, &[])
    }
    fn transact(&mut self, range: Range<usize>, s: &str, carets: &[usize]) {
        if range.is_empty() && s.is_empty() {
            return;
        }
        let before = self.selection;
        let before_extra = std::mem::take(&mut self.extra);
        let mut removed = String::new();
        if !range.is_empty() {
            assert!(self.append_range(range.clone(), &mut removed));
        }
        let at = range.start;
        self.splice(range, s);
        self.move_to(carets.first().copied().unwrap_or(at + s.len()), false);
        for &p in carets.iter().skip(1) {
            let caret = self.snap(p);
            if caret != self.caret() && self.extra.last().is_none_or(|s| s.caret != caret) {
                self.extra.push(Selection {
                    anchor: caret,
                    caret,
                });
            }
        }
        self.redo.clear();
        let change = Change {
            before,
            before_extra,
            after_extra: self.extra.clone(),
            after: self.selection,
            at,
            removed,
            inserted: s.to_owned(),
        };
        // Keep the newest change even if it exceeds the entire budget.
        let bytes = change.bytes();
        let remaining = (16usize * 1024 * 1024).saturating_sub(bytes);
        while self.undo.len() >= 256 || self.undo_bytes > remaining {
            self.undo_bytes -= self.undo.pop_front().unwrap().bytes();
        }
        self.undo_bytes += bytes;
        self.undo.push_back(change);
    }
    pub fn can_undo(&self) -> bool {
        !self.undo.is_empty()
    }
    pub fn can_redo(&self) -> bool {
        !self.redo.is_empty()
    }
    pub fn undo(&mut self) {
        if let Some(c) = self.undo.pop_back() {
            self.undo_bytes -= c.bytes();
            self.splice(c.at..c.at + c.inserted.len(), &c.removed);
            self.selection = c.before;
            self.extra.clone_from(&c.before_extra);
            self.redo.push(c);
        }
    }
    pub fn redo(&mut self) {
        if let Some(c) = self.redo.pop() {
            self.splice(c.at..c.at + c.removed.len(), &c.inserted);
            self.selection = c.after;
            self.extra.clone_from(&c.after_extra);
            self.undo_bytes += c.bytes();
            self.undo.push_back(c);
        }
    }
}

mod formatting;
mod multicursor;
#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn grapheme_and_joining_edits() {
        let mut d = Document::new("A👨‍👩‍👧‍👦e\u{301}", true);
        d.move_to(usize::MAX, false);
        d.delete(false);
        d.delete(false);
        assert_eq!(d.text(), "A");
        d.undo();
        d.undo();
        assert_eq!(d.column(), 3);
        d.move_to(1, false);
        d.move_horizontal(true, true);
        assert_eq!(d.selected_text(), "👨‍👩‍👧‍👦");
        d.insert("π");
        assert_eq!(d.text(), "Aπe\u{301}");
        d.undo();
        assert_eq!(d.selected_text(), "👨‍👩‍👧‍👦");
        d.redo();
        assert_eq!(d.selected_text(), "");
    }
    #[test]
    fn index_survives_multiline_replacement_and_history() {
        let mut d = Document::new("ab\nxyz\nworld\n", true);
        d.move_to(1, false);
        d.move_to(8, true);
        d.insert("123\r\n456\n");
        assert_eq!(d.text(), "a123\n456\norld\n");
        assert_eq!(d.row(), 2);
        assert_eq!(d.line(2), "orld");
        d.undo();
        assert_eq!(d.line(1), "xyz");
        d.redo();
        d.move_vertical(-1, false);
        d.delete(false);
        assert_eq!(d.line(0), "a123456");
        d.select_all();
        d.insert("清");
        assert_eq!(d.line_count(), 1);
        d.undo();
        assert_eq!(d.line(1), "orld");
        d.insert("new");
        assert!(!d.can_redo());
    }
    #[test]
    fn one_line_input_normalizes_pastes() {
        let mut d = Document::new("", false);
        d.insert("a\nb\rc\r\nd");
        assert_eq!(d.text(), "a b c d")
    }
}

#[test]
fn multiline_mode_and_byte_rows() {
    let d = Document::new("α\nβ", true);
    assert!(d.is_multiline());
    assert_eq!(d.row_at(2), 0);
    assert_eq!(d.row_at(3), 1);
    assert_eq!(d.row_at(usize::MAX), 1);
    let single = Document::new(d.text(), false);
    assert!(!single.is_multiline());
    assert_eq!(single.row_at(3), 0);
}

#[test]
fn history_budget_tracks_eviction_undo_redo_and_branching() {
    let mut d = Document::new("", true);
    for _ in 0..300 {
        d.insert("ş");
    }
    assert_eq!((d.undo.len(), d.undo_bytes), (256, 512));
    d.undo();
    assert_eq!(d.undo_bytes, 510);
    d.redo();
    assert_eq!(d.undo_bytes, 512);
    d.undo();
    d.insert("!");
    assert_eq!(d.undo_bytes, 511);
    assert!(!d.can_redo());
    for _ in 0..256 {
        d.undo();
    }
    assert_eq!(d.undo_bytes, 0);
    assert_eq!(d.text(), "ş".repeat(44));
}
