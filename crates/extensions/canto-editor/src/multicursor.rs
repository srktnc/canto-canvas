//! Literal search and transactional multi-caret edits.
use super::{Document, Selection, normalize};
use std::ops::Range;

impl Selection {
    pub(super) fn range(self) -> Range<usize> {
        self.anchor.min(self.caret)..self.anchor.max(self.caret)
    }
}

impl Document {
    /// Non-overlapping literal matches. Never splits a grapheme or accepts an empty query.
    pub fn matches<'a>(&'a self, query: &'a str) -> impl Iterator<Item = Range<usize>> + 'a {
        self.text()
            .match_indices(query)
            .filter_map(move |(start, s)| {
                let end = start + s.len();
                (!query.is_empty() && self.snap(start) == start && self.snap(end) == end)
                    .then_some(start..end)
            })
    }
    /// Select the next or previous occurrence, wrapping once.
    pub fn find(&mut self, query: &str, backward: bool) -> bool {
        if query.is_empty() {
            return false;
        }
        let range = self.selection();
        let hit = if backward {
            self.matches(query)
                .take_while(|r| r.end <= range.start)
                .last()
                .or_else(|| self.matches(query).last())
        } else {
            self.matches(query)
                .find(|r| r.start >= range.end)
                .or_else(|| self.matches(query).next())
        };
        if let Some(hit) = hit {
            self.select(hit);
            true
        } else {
            false
        }
    }
    /// Select a UTF-8 byte range, snapping endpoints to grapheme boundaries.
    pub fn select(&mut self, range: Range<usize>) {
        self.move_to(range.start, false);
        self.move_to(range.end, true);
    }
    pub fn selections(&self) -> impl Iterator<Item = Range<usize>> + '_ {
        std::iter::once(self.selection()).chain(self.extra.iter().map(|s| s.range()))
    }
    pub fn caret_count(&self) -> usize {
        1 + self.extra.len()
    }
    pub fn clear_secondary(&mut self) {
        self.extra.clear()
    }
    /// Add a non-overlapping selection or insertion point. Returns false for duplicates.
    pub fn add_selection(&mut self, range: Range<usize>) -> bool {
        let s = Selection {
            anchor: self.snap(range.start),
            caret: self.snap(range.end),
        };
        let next = s.range();
        if self.selections().any(|r| {
            r == next
                || r.start < next.end && next.start < r.end
                || r.is_empty() && next.contains(&r.start)
                || next.is_empty() && r.contains(&next.start)
        }) {
            return false;
        }
        self.extra.push(s);
        true
    }
    /// Extend the selection set by one occurrence of the primary selection.
    pub fn add_next(&mut self) -> bool {
        let q = self.selected_text();
        if q.is_empty() {
            return false;
        }
        let end = self.selections().map(|r| r.end).max().unwrap();
        let next = self.matches(q).find(|r| r.start >= end);
        next.is_some_and(|r| self.add_selection(r))
    }
    /// Distribute one clipboard line per selection in document order when
    /// counts match. Otherwise paste the entire payload at every caret.
    pub fn paste(&mut self, text: &str) {
        if self.extra.is_empty() {
            self.insert(text);
            return;
        }
        let source = normalize(text, true);
        let mut lines = source.split('\n').collect::<Vec<_>>();
        if lines.len() == self.caret_count() + 1 && lines.last() == Some(&"") {
            lines.pop();
        }
        if lines.len() != self.caret_count() {
            self.insert(text);
            return;
        }
        let mut ranges = self.selections().collect::<Vec<_>>();
        ranges.sort_unstable_by_key(|r| r.start);
        let start = ranges[0].start;
        let mut last = start;
        let mut replacement = String::new();
        let mut carets = Vec::with_capacity(ranges.len());
        for (range, line) in ranges.into_iter().zip(lines) {
            assert!(self.append_range(last..range.start, &mut replacement));
            replacement.push_str(line);
            carets.push(start + replacement.len());
            last = range.end;
        }
        self.transact(start..last, &replacement, &carets);
    }
    /// Replace every exact match in one undoable transaction.
    pub fn replace_all(&mut self, query: &str, replacement: &str) -> usize {
        if query.is_empty() {
            return 0;
        }
        let ranges: Vec<_> = self.matches(query).collect();
        let count = ranges.len();
        if count > 0 {
            self.edit_many(ranges, &normalize(replacement, self.multiline), false)
        }
        count
    }
    pub(super) fn delete_many(&mut self, forward: bool) {
        let ranges = self
            .selections()
            .map(|r| {
                if !r.is_empty() {
                    return r;
                }
                let pos = self.neighbor(r.start, forward);
                r.start.min(pos)..r.end.max(pos)
            })
            .collect();
        self.edit_many(ranges, "", true)
    }
    pub(super) fn edit_many(&mut self, mut ranges: Vec<Range<usize>>, s: &str, keep_carets: bool) {
        ranges.sort_unstable_by_key(|r| (r.start, r.end));
        let start = ranges[0].start;
        let mut replacement = String::new();
        let mut last = start;
        let mut carets = vec![];
        for r in ranges {
            if r.start >= last {
                assert!(self.append_range(last..r.start, &mut replacement));
                replacement.push_str(s);
                let pos = start + replacement.len();
                if carets.last() != Some(&pos) {
                    carets.push(pos)
                }
            }
            last = last.max(r.end);
        }
        self.transact(
            start..last,
            &replacement,
            if keep_carets { &carets } else { &[] },
        );
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn literal_search_wrap_and_replace_preserve_clusters() {
        let mut d = Document::new("π e\u{301} π\nπ", true);
        assert!(!d.find("e", false));
        assert!(!d.find("", false));
        assert!(d.find("π", true));
        assert_eq!(d.row(), 1);
        assert!(d.find("π", false));
        assert_eq!(d.selection(), 0..2);
        assert_eq!(d.replace_all("π", "A\nB"), 3);
        assert_eq!(d.text(), "A\nB e\u{301} A\nB\nA\nB");
        d.undo();
        assert_eq!(d.text(), "π e\u{301} π\nπ");
        assert_eq!(d.selected_text(), "π");
    }
    #[test]
    fn multi_caret_transaction_roundtrip() {
        let mut d = Document::new("red green red red", true);
        d.select(0..3);
        assert!(d.add_next());
        assert!(d.add_next());
        assert!(!d.add_next());
        d.insert("青");
        d.insert("!");
        assert_eq!(d.text(), "青! green 青! 青!");
        d.delete(false);
        assert_eq!(d.text(), "青 green 青 青");
        d.undo();
        d.undo();
        d.undo();
        assert_eq!(d.text(), "red green red red");
        assert_eq!(d.caret_count(), 3);
        d.redo();
        assert_eq!(d.text(), "青 green 青 青");
        d.move_to(0, false);
        assert_eq!(d.caret_count(), 1);
    }
    #[test]
    fn adjacent_backspaces_collapse_without_duplicate_insertions() {
        let mut d = Document::new("abc", true);
        d.move_to(1, false);
        assert!(d.add_selection(2..2));
        assert!(!d.add_selection(2..2));
        d.delete(false);
        assert_eq!(d.text(), "c");
        assert_eq!(d.caret_count(), 1);
        d.insert("d");
        assert_eq!(d.text(), "dc");
    }
}

#[test]
fn paste_per_caret_is_one_unicode_safe_edit() {
    let mut d = Document::new("a b", true);
    d.select(2..3);
    assert!(d.add_selection(0..1));
    d.paste("猫\r\n💡\r\n");
    assert_eq!(d.text(), "猫 💡");
    assert_eq!(d.caret_count(), 2);
    d.undo();
    assert_eq!(d.text(), "a b");
    assert_eq!(d.caret_count(), 2);
    d.paste("one");
    assert_eq!(d.text(), "one one");
}
