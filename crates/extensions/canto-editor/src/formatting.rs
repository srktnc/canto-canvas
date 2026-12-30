use super::*;
impl Document {
    /// Indent or outdent selected lines as one undo step. A selection ending
    /// at column zero excludes the following line.
    pub fn indent_lines(&mut self, outdent: bool) -> bool {
        if !self.multiline || !self.extra.is_empty() {
            return false;
        }
        let sel = self.selection();
        let start = self.line_range(self.row_at(sel.start)).start;
        let last = self.row_at(sel.end - usize::from(!sel.is_empty()));
        let end = self.line_range(last).end;
        let mut edited = String::new();
        for (i, line) in self.text()[start..end].split('\n').enumerate() {
            if i != 0 {
                edited.push('\n')
            }
            if outdent {
                let skip = if line.starts_with('\t') {
                    1
                } else {
                    line.bytes().take(4).take_while(|b| *b == b' ').count()
                };
                edited.push_str(&line[skip..]);
            } else {
                edited.push_str("    ");
                edited.push_str(line)
            }
        }
        if edited == self.text()[start..end] {
            return false;
        }
        let reverse = self.selection.anchor > self.selection.caret;
        let cursor = self.caret();
        self.replace(start..end, &edited);
        if sel.is_empty() {
            let next = if outdent {
                cursor.saturating_sub(end - start - edited.len()).max(start)
            } else {
                cursor + 4
            };
            self.move_to(next, false);
        } else {
            let stop = start + edited.len();
            self.move_to(if reverse { stop } else { start }, false);
            self.move_to(if reverse { start } else { stop }, true);
        }
        self.undo.back_mut().unwrap().after = self.selection;
        true
    }

    /// Wrap or unwrap the primary selection with Markdown delimiters.
    pub fn toggle_markup(&mut self, marker: &str) -> bool {
        if !matches!(marker, "**" | "_" | "~~" | "`") || !self.extra.is_empty() {
            return false;
        }
        let range = self.selection();
        let remove = self.text()[..range.start].ends_with(marker)
            && self.text()[range.end..].starts_with(marker);
        let len = range.len();
        let start = if remove {
            range.start - marker.len()
        } else {
            range.start + marker.len()
        };
        if remove {
            let value = self.selected_text().to_owned();
            self.replace(start..range.end + marker.len(), &value);
        } else {
            let value = format!("{marker}{}{marker}", self.selected_text());
            self.replace(range, &value);
        }
        self.select(start..start + len);
        self.undo.back_mut().unwrap().after = self.selection;
        true
    }
}
#[test]
fn unicode_cursor_matches_segmenter_at_every_byte() {
    for text in [
        "aπe\u{301} 👨‍👩‍👧‍👦!",
        "🇹🇷🇩🇪🇺🇸",
        "क्ष\nשָׁלוֹם\n",
        "\u{600}a\n\u{301}",
    ] {
        let d = Document::new(text, true);
        let edges: Vec<_> = text
            .grapheme_indices(true)
            .map(|(i, _)| i)
            .chain([text.len()])
            .collect();
        for i in 0..=text.len() {
            assert_eq!(
                d.snap(i),
                *edges.iter().find(|p| **p >= i).unwrap(),
                "{text} byte {i}"
            )
        }
    }
}
#[test]
fn multiline_indent_and_markup_are_undoable() {
    let mut doc = Document::new("π\nb\nc", true);
    doc.select(0..5);
    assert!(doc.indent_lines(false));
    assert_eq!(doc.text(), "    π\n    b\nc");
    doc.undo();
    assert_eq!(doc.selected_text(), "π\nb\n");
    doc.redo();
    assert!(doc.indent_lines(true));
    assert_eq!(doc.text(), "π\nb\nc");
    doc.select(0..2);
    assert!(doc.toggle_markup("**"));
    assert_eq!(doc.selected_text(), "π");
    assert_eq!(doc.text(), "**π**\nb\nc");
    assert!(doc.toggle_markup("**"));
    doc.undo();
    assert_eq!(doc.selected_text(), "π");
}

impl Document {
    /// Toggle a line comment after indentation on each nonblank selected line.
    pub fn toggle_line_comment(&mut self, prefix: &str) -> bool {
        if !self.multiline
            || prefix.is_empty()
            || prefix.contains(['\n', '\r'])
            || !self.extra.is_empty()
        {
            return false;
        }
        let sel = self.selection();
        let first = self.row_at(sel.start);
        let last = self.row_at(sel.end - usize::from(!sel.is_empty()));
        let remove = (first..=last).all(|i| {
            let s = self.line(i).trim_start();
            s.is_empty() || s.starts_with(prefix)
        });
        let mut lines = String::new();
        let mut changed = false;
        for i in first..=last {
            if i > first {
                lines.push('\n');
            }
            let s = self.line(i);
            let body = s.trim_start();
            lines.push_str(&s[..s.len() - body.len()]);
            if body.is_empty() {
                continue;
            }
            changed = true;
            if remove {
                let rest = &body[prefix.len()..];
                lines.push_str(rest.strip_prefix(' ').unwrap_or(rest));
            } else {
                lines.push_str(prefix);
                lines.push(' ');
                lines.push_str(body);
            }
        }
        if !changed {
            return false;
        }
        let start = self.line_range(first).start;
        self.replace(start..self.line_range(last).end, &lines);
        self.select(start..start + lines.len());
        self.undo.back_mut().unwrap().after = self.selection;
        true
    }
}
#[test]
fn comments_preserve_indent_and_unicode() {
    let mut d = Document::new("  π\n\n  β", true);
    d.select_all();
    assert!(d.toggle_line_comment("//"));
    assert_eq!(d.text(), "  // π\n\n  // β");
    assert!(d.toggle_line_comment("//"));
    assert_eq!(d.text(), "  π\n\n  β");
}
