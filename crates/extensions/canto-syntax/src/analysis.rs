//! Optional local Rust and Markdown analysis. No server, network or workspace crawl.
use super::{Span, rust_syntax};
use canto_editor::Document;
use femtovg::Color;
use pulldown_cmark::{Event, Parser as Markdown, Tag};
use std::{
    collections::{BTreeSet, HashMap},
    ops::Range,
};
use tree_sitter::{InputEdit, Parser, Point, Query, QueryCursor, StreamingIterator, Tree};
use unicode_segmentation::UnicodeSegmentation;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Language {
    Rust,
    Markdown,
    Plain,
}

#[derive(Debug)]
pub struct Section {
    pub title: String,
    pub lines: Range<usize>,
}

/// A snapshot of a document's syntax. Call [Self::sync] on document revision changes.
pub struct Analysis {
    language: Language,
    rust: Option<RustParser>,
    previous: String,
    colors: HashMap<usize, Vec<Span>>,
    sections: Vec<Section>,
    words: BTreeSet<String>,
    large: bool,
}
struct RustParser {
    parser: Parser,
    query: Query,
    tree: Option<Tree>,
}
fn point(source: &str, pos: usize) -> Point {
    let prefix = &source[..pos];
    Point {
        row: prefix.bytes().filter(|&b| b == b'\n').count(),
        column: prefix.rsplit_once('\n').map_or(pos, |(_, s)| s.len()),
    }
}
/// Collapse edits since the last frame into one changed byte window.
fn changed(old: &str, new: &str) -> InputEdit {
    let mut start = old
        .bytes()
        .zip(new.bytes())
        .take_while(|(a, b)| a == b)
        .count();
    while !old.is_char_boundary(start) || !new.is_char_boundary(start) {
        start -= 1
    }
    let mut tail = old[start..]
        .bytes()
        .rev()
        .zip(new[start..].bytes().rev())
        .take_while(|(a, b)| a == b)
        .count();
    while !old.is_char_boundary(old.len() - tail) || !new.is_char_boundary(new.len() - tail) {
        tail -= 1
    }
    InputEdit {
        start_byte: start,
        old_end_byte: old.len() - tail,
        new_end_byte: new.len() - tail,
        start_position: point(old, start),
        old_end_position: point(old, old.len() - tail),
        new_end_position: point(new, new.len() - tail),
    }
}
fn tone(group: &str) -> Option<(&'static str, bool)> {
    let color = match group.split('.').next()? {
        "keyword" | "attribute" => "c2a6ff",
        "comment" => "8d99b6",
        "string" | "escape" => "86e2be",
        "type" | "constructor" => "7cdeff",
        "constant" => "ffad87",
        "function" => "f6d390",
        "property" => "93b5ff",
        "error" => "ff8d97",
        _ => return None,
    };
    Some((color, group == "error"))
}
fn span(
    colors: &mut HashMap<usize, Vec<Span>>,
    d: &Document,
    range: Range<usize>,
    ink: &str,
    underline: bool,
) {
    let mut i = d.row_at(range.start);
    while i < d.line_count() {
        let line = d.line_range(i);
        if line.start >= range.end {
            break;
        }
        let a = range.start.max(line.start);
        let b = range.end.min(line.end);
        if a < b {
            colors.entry(i).or_default().push(Span {
                range: a - line.start..b - line.start,
                ink: Color::hex(ink),
                underline,
            });
        }
        i += 1;
    }
}
impl Analysis {
    pub fn new(language: Language) -> Result<Self, String> {
        let rust = if language == Language::Rust {
            let lang = tree_sitter_rust::LANGUAGE.into();
            let mut parser = Parser::new();
            parser.set_language(&lang).map_err(|e| e.to_string())?;
            let query=Query::new(&lang,&format!("{}\n(ERROR) @error\n[(function_item) (struct_item) (enum_item) (impl_item) (trait_item) (mod_item)] @symbol",tree_sitter_rust::HIGHLIGHTS_QUERY)).map_err(|e|e.to_string())?;
            Some(RustParser {
                parser,
                query,
                tree: None,
            })
        } else {
            None
        };
        Ok(Self {
            language,
            rust,
            previous: String::new(),
            colors: HashMap::new(),
            sections: vec![],
            words: BTreeSet::new(),
            large: false,
        })
    }
    pub fn language(&self) -> Language {
        self.language
    }
    pub fn sections(&self) -> &[Section] {
        &self.sections
    }
    pub fn large_file_mode(&self) -> bool {
        self.large
    }
    pub fn sync(&mut self, d: &Document) {
        // Query the piece table before requesting a contiguous snapshot.
        let large = d.len_bytes() > 1_048_576 || d.line_count() > 20_000;
        if self.large && large {
            return;
        }
        if !large && !self.large && self.previous == d.text() {
            return;
        }
        self.colors.clear();
        self.sections.clear();
        self.words.clear();
        self.large = large;
        if self.large {
            self.previous.clear();
            if let Some(rust) = &mut self.rust {
                rust.tree = None
            }
            return;
        }
        let source = d.text();
        self.words.extend(
            source
                .unicode_words()
                .filter(|s| s.len() > 2 && s.len() < 64 && s.starts_with(char::is_alphabetic))
                .map(str::to_owned),
        );
        if let Some(rust) = &mut self.rust {
            self.words.extend(
                [
                    "enum", "fn", "impl", "let", "match", "mut", "pub", "return", "struct",
                    "trait", "use", "while",
                ]
                .map(str::to_owned),
            );
            if let Some(tree) = &mut rust.tree {
                tree.edit(&changed(&self.previous, source))
            }
            rust.tree = rust.parser.parse(source, rust.tree.as_ref());
            if let Some(tree) = &rust.tree {
                let mut cursor = QueryCursor::new();
                let mut caps = cursor.captures(&rust.query, tree.root_node(), source.as_bytes());
                while let Some((found, i)) = caps.next() {
                    let capture = found.captures()[*i];
                    let node = capture.node;
                    let kind = rust.query.capture_names()[capture.index as usize];
                    if kind == "symbol" {
                        let name = node
                            .child_by_field_name("name")
                            .or_else(|| node.child_by_field_name("type"));
                        if let Some(name) = name {
                            self.sections.push(Section {
                                title: source[name.byte_range()].to_owned(),
                                lines: node.start_position().row..node.end_position().row + 1,
                            });
                        }
                    } else if let Some((ink, underline)) = tone(kind) {
                        span(&mut self.colors, d, node.byte_range(), ink, underline);
                    }
                }
            }
        } else if self.language == Language::Markdown {
            for (event, range) in Markdown::new(source).into_offset_iter() {
                let (ink, underline) = match event {
                    Event::Start(Tag::Heading { .. }) => {
                        let i = d.row_at(range.start);
                        if let Some(prev) = self.sections.last_mut() {
                            prev.lines.end = i
                        }
                        self.sections.push(Section {
                            title: d.line(i).trim_start_matches('#').trim().into(),
                            lines: i..d.line_count(),
                        });
                        ("c4a6ff", true)
                    }
                    Event::Start(Tag::Strong) => ("f6d390", false),
                    Event::Start(Tag::Emphasis) => ("ffa48b", false),
                    Event::Start(Tag::Link { .. }) => ("7cdeff", true),
                    Event::Start(Tag::CodeBlock(_)) | Event::Code(_) => ("86e2be", false),
                    _ => continue,
                };
                span(&mut self.colors, d, range, ink, underline);
            }
        }
        self.previous.clear();
        self.previous.push_str(source);
    }
    /// An incremental LSP content change relative to the last sync. The host
    /// sends this before calling sync. Large inputs require host-owned deltas.
    pub fn lsp_change(&self, d: &Document) -> Option<serde_json::Value> {
        if self.large
            || d.len_bytes() > 1_048_576
            || d.line_count() > 20_000
            || self.previous == d.text()
        {
            return None;
        }
        let edit = changed(&self.previous, d.text());
        let position = |byte: usize, at: Point| {
            serde_json::json!({
                "line":at.row,"character":self.previous[byte-at.column..byte].encode_utf16().count()
            })
        };
        Some(serde_json::json!({
            "range":{"start":position(edit.start_byte,edit.start_position),"end":position(edit.old_end_byte,edit.old_end_position)},
            "text":&d.text()[edit.start_byte..edit.new_end_byte]
        }))
    }
    /// Position for a host-supplied LSP completion, hover or definition request.
    pub fn lsp_position(d: &Document) -> serde_json::Value {
        let row = d.row();
        let left = &d.line(row)[..d.caret() - d.line_range(row).start];
        serde_json::json!({"line":row,"character":left.encode_utf16().count()})
    }
    /// Apply a plain LSP TextEdit as one undo step. Reject stale responses and
    /// endpoints inside surrogate pairs or graphemes before moving the caret.
    pub fn apply_lsp_edit(
        d: &mut Document,
        revision: u64,
        edit: &serde_json::Value,
    ) -> Result<(), String> {
        if revision != d.revision() {
            return Err("stale LSP edit".into());
        }
        let text = edit["newText"].as_str().ok_or("missing LSP newText")?;
        if !d.is_multiline() && text.contains(['\r', '\n']) {
            return Err("multiline edit for single-line document".into());
        }
        let endpoint = |name: &str| -> Option<usize> {
            let pos = &edit["range"][name];
            let row = usize::try_from(pos["line"].as_u64()?).ok()?;
            let target = usize::try_from(pos["character"].as_u64()?).ok()?;
            if row >= d.line_count() {
                return None;
            }
            let mut units = 0;
            let mut offset = d.line_range(row).start;
            for g in d.line(row).graphemes(true) {
                if units >= target {
                    break;
                }
                units += g.encode_utf16().count();
                offset += g.len();
            }
            (units == target).then_some(offset)
        };
        let start = endpoint("start").ok_or("invalid LSP start")?;
        let end = endpoint("end").ok_or("invalid LSP end")?;
        if start > end {
            return Err("reversed LSP edit".into());
        }
        d.replace_range(start..end, text)
    }
    /// Source line spans for Editor::draw_styled. Large Rust files use visible-line coloring.
    pub fn spans(&self, row: usize, text: &str) -> Vec<Span> {
        if self.large && self.language == Language::Rust {
            return rust_syntax(row, text);
        }
        self.colors.get(&row).cloned().unwrap_or_default()
    }
    fn prefix(d: &Document) -> &str {
        let row = d.row();
        let left = &d.line(row)[..d.caret() - d.line_range(row).start];
        left.rsplit(|c: char| !c.is_alphanumeric() && c != '_')
            .next()
            .unwrap_or("")
    }
    /// Same-document words and language keywords, sorted lexically.
    pub fn suggestions<'a>(&'a self, d: &Document) -> Vec<&'a str> {
        let prefix = Self::prefix(d);
        if prefix.is_empty() {
            return vec![];
        }
        self.words
            .range(prefix.to_string()..)
            .take_while(|w| w.starts_with(prefix))
            .filter(|w| *w != prefix)
            .take(8)
            .map(String::as_str)
            .collect()
    }
    pub fn complete(d: &mut Document, word: &str) -> bool {
        let prefix = Self::prefix(d);
        if prefix.is_empty()
            || !word.starts_with(prefix)
            || word == prefix
            || !d.selection().is_empty()
        {
            return false;
        }
        d.insert(&word[prefix.len()..]);
        true
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn multiline_rust_edit_updates_tree_and_completion() {
        let mut d = Document::new("fn colorize() {\n  /* test\n     block */\n}\ncol", true);
        let mut a = Analysis::new(Language::Rust).unwrap();
        a.sync(&d);
        assert_eq!(a.sections[0].lines, 0..4);
        assert_eq!(a.sections[0].title, "colorize");
        assert!(!a.spans(2, d.line(2)).is_empty());
        d.move_to(d.text().len(), false);
        assert!(a.suggestions(&d).contains(&"colorize"));
        assert!(Analysis::complete(&mut d, "colorize"));
        d.select(3..11);
        d.insert("renk");
        a.sync(&d);
        assert_eq!(a.sections[0].title, "renk");
        let tree = a.rust.as_ref().unwrap().tree.as_ref().unwrap();
        assert_eq!(tree.root_node().end_byte(), d.text().len());
    }
    #[test]
    fn markdown_headings_define_sections() {
        let d = Document::new("# Intro\n**bold** and `code`\n## More\n[x](local)", true);
        let mut a = Analysis::new(Language::Markdown).unwrap();
        a.sync(&d);
        assert_eq!(a.sections[0].lines, 0..2);
        assert_eq!(a.sections[1].lines, 2..4);
        assert_eq!(a.spans(1, d.line(1)).len(), 2);
    }
    #[test]
    fn lsp_edit_checks_revision_and_utf16_boundaries() {
        use serde_json::json;
        let mut d = Document::new("🦀a\ne\u{301}!", true);
        let mut a = Analysis::new(Language::Plain).unwrap();
        a.sync(&d);
        let edit = |n| json!({"range":{"start":{"line":0,"character":n},"end":{"line":1,"character":2}},"newText":"hi"});
        let revision = d.revision();
        assert!(Analysis::apply_lsp_edit(&mut d, revision, &edit(1)).is_err());
        assert_eq!(d.caret(), 0);
        assert!(d.add_selection(4..5));
        Analysis::apply_lsp_edit(&mut d, revision, &edit(2)).unwrap();
        assert_eq!(d.text(), "🦀hi!");
        assert_eq!(Analysis::lsp_position(&d), json!({"line":0,"character":4}));
        let change = a.lsp_change(&d).unwrap();
        assert_eq!(change["text"], "hi");
        assert_eq!(change["range"], edit(2)["range"]);
        assert!(Analysis::apply_lsp_edit(&mut d, revision, &edit(2)).is_err());
        d.undo();
        assert_eq!(d.selections().collect::<Vec<_>>(), [0..0, 4..5]);
        assert!(a.lsp_change(&d).is_none());
        assert_eq!(d.text(), "🦀a\ne\u{301}!");
    }
    #[test]
    fn large_input_limits_full_analysis() {
        let d = Document::new(&"let a = 1;\n".repeat(99_999), true);
        let mut a = Analysis::new(Language::Rust).unwrap();
        a.sync(&d);
        assert!(a.large_file_mode());
        assert!(!a.spans(92_000, d.line(92_000)).is_empty());
        assert!(a.previous.is_empty() && a.colors.is_empty());
    }
}
