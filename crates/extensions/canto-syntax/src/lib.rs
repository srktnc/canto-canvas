//! Stateless line highlighting plus feature-gated local analysis.
use femtovg::Color;
use std::ops::Range;
use unicode_segmentation::UnicodeSegmentation;
#[cfg(feature = "code")]
mod analysis;
#[cfg(feature = "code")]
pub use analysis::{Analysis, Language, Section};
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
