//! Keep graphemes atomic when a color glyph interrupts shaped text.
use crate::{Align, Canvas, Paint, Rect, emoji};
use canto_text::LineMap;
use rustybuzz::ttf_parser::GlyphId;
use std::ops::Range;
use unicode_bidi::{Level, ParagraphBidiInfo};
use unicode_segmentation::UnicodeSegmentation;

/// Logical ranges with a single resolved bidi level and a single rendering path.
pub fn parts<'a>(
    text: &'a str,
    levels: &'a [Level],
) -> impl Iterator<Item = (Range<usize>, Option<GlyphId>)> + 'a {
    let mut graphemes = text
        .grapheme_indices(true)
        .map(|(i, g)| (i, g.len(), emoji::glyph(g)))
        .peekable();
    std::iter::from_fn(move || {
        let (start, len, id) = graphemes.next()?;
        let mut end = start + len;
        if id.is_none() {
            while let Some(&(i, n, None)) = graphemes.peek() {
                if levels[i] != levels[start] {
                    break;
                }
                end += n;
                graphemes.next();
            }
        }
        Some((start..end, id))
    })
}

struct Piece {
    range: Range<usize>,
    id: Option<GlyphId>,
    rtl: bool,
    width: f32,
    metrics: Option<femtovg::TextMetrics>,
}

pub struct MixedLine {
    pieces: Vec<Piece>,
    pub width: f32,
}

impl MixedLine {
    pub fn new(
        text: &str,
        p: &Paint,
        measure: impl Fn(&str) -> Option<femtovg::TextMetrics>,
    ) -> Option<Self> {
        if text.is_ascii() || !text.graphemes(true).any(|g| emoji::glyph(g).is_some()) {
            return None;
        }
        let bidi = ParagraphBidiInfo::new(text, None);
        let levels = bidi.reordered_levels(0..text.len());
        let mut logical: Vec<_> = parts(text, &levels)
            .map(|(range, id)| {
                let rtl = levels[range.start].is_rtl();
                let metrics = if id.is_none() {
                    measure(&text[range.clone()])
                } else {
                    None
                };
                let width = if id.is_some() {
                    p.font_size() + p.letter_spacing()
                } else {
                    metrics.as_ref().map_or(0., |m| m.width())
                };
                Some(Piece {
                    range,
                    id,
                    rtl,
                    width,
                    metrics,
                })
            })
            .collect();
        let resolved: Vec<_> = logical
            .iter()
            .map(|piece| levels[piece.as_ref().unwrap().range.start])
            .collect();
        let pieces: Vec<_> = ParagraphBidiInfo::reorder_visual(&resolved)
            .into_iter()
            .map(|i| logical[i].take().unwrap())
            .collect();
        Some(Self {
            width: pieces.iter().map(|p| p.width).sum(),
            pieces,
        })
    }

    pub fn map(&self, text: &str) -> LineMap {
        let mut x = 0.;
        let mut map = LineMap::default();
        for piece in &self.pieces {
            let range = piece.range.clone();
            if let Some(metrics) = &piece.metrics {
                map.append_run(
                    LineMap::directional(&text[range.clone()], metrics, piece.rtl),
                    range.start,
                    x,
                );
            } else {
                map.append_object(range, x, piece.width, piece.rtl);
            }
            x += piece.width;
        }
        map
    }

    pub fn draw(
        &self,
        c: &mut Canvas,
        mut b: Rect,
        text: &str,
        paint: &Paint,
        alpha: f32,
        mut shadow: impl FnMut(&mut Canvas, Rect, &str, &Paint),
    ) {
        let mut run = emoji::Run::default();

        for piece in &self.pieces {
            b.w = piece.width;
            let part = &text[piece.range.clone()];
            let painted = piece
                .id
                .and_then(|id| run.push(c, id, b, paint.font_size()));
            if painted.is_none() {
                run.flush(c, alpha);
                shadow(c, b, part, paint);
                c.text(b, part, paint.clone(), Align::Left);
            }
            b.x += b.w;
        }
        run.flush(c, alpha);
    }
}
