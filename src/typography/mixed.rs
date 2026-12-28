//! Keep graphemes atomic when a color glyph interrupts shaped text.
use super::*;
use rustybuzz::ttf_parser::GlyphId;
use unicode_bidi::{Level, ParagraphBidiInfo};

/// Logical ranges with a single resolved bidi level and a single rendering path.
pub(super) fn parts<'a>(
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

pub(crate) struct MixedLine {
    pieces: Vec<Piece>,
    pub(crate) width: f32,
}

impl MixedLine {
    pub(crate) fn new(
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

    pub(crate) fn map(&self, text: &str) -> LineMap {
        let mut x = 0.;
        let mut stops = Vec::new();
        for piece in &self.pieces {
            let range = piece.range.clone();
            if let Some(metrics) = &piece.metrics {
                for mut cell in LineMap::directional(&text[range.clone()], metrics, piece.rtl).stops
                {
                    cell.start += range.start;
                    cell.end += range.start;
                    cell.left += x;
                    cell.right += x;
                    stops.push(cell);
                }
            } else {
                stops.push(Cell {
                    start: range.start,
                    end: range.end,
                    left: x,
                    right: x + piece.width,
                    rtl: piece.rtl,
                });
            }
            x += piece.width;
        }
        LineMap { stops }
    }

    pub(crate) fn draw(
        &self,
        c: &mut Canvas,
        mut b: Rect,
        text: &str,
        paint: &Paint,
        style: Option<&Style>,
    ) {
        let mut run = emoji::Run::default();
        let alpha = style.map_or(1., |s| s.color.a);
        for piece in &self.pieces {
            b.w = piece.width;
            let part = &text[piece.range.clone()];
            let painted = piece
                .id
                .and_then(|id| run.push(c, id, b, paint.font_size()));
            if painted.is_none() {
                run.flush(c, alpha);
                if let Some(s) = style {
                    s.decoration.text_shadows(c, b, part, paint, Align::Left);
                }
                c.text(b, part, paint.clone(), Align::Left);
            }
            b.x += b.w;
        }
        run.flush(c, alpha);
    }
}

#[cfg(all(test, target_os = "macos"))]
mod tests {
    use super::*;
    #[test]
    fn rtl_emoji_is_one_selectable_cell_in_plain_and_rich_lines() {
        let fonts = Fonts::default();
        let s = Style::default();
        let p = s.text.paint(&fonts, None, s.size, s.weight, s.color);
        let text = "אב👩🏽‍💻גד";
        let mixed = fonts.mixed(text, &p).unwrap();
        let map = mixed.map(text);
        let range = 4..text.len() - 4;
        let spans = map.highlight(range.clone());
        assert_eq!(spans.len(), 1);
        let [(x, w)] = spans[..] else { unreachable!() };
        assert!((w - s.size).abs() < 0.001);
        let r = Rect::new(0., 0., mixed.width, 40.);
        let mut para = paragraph::Paragraph::new();
        para.push_text(text, Default::default());
        for (dx, pos) in [(0.2, range.end), (0.8, range.start)] {
            let at = x + dx * w;
            assert_eq!(s.text.index_at(&fonts, r, text, &s, at, 10.), pos);
            assert_eq!(para.hit(&fonts, &s, r, at, 10.).0, pos);
        }
    }
}
