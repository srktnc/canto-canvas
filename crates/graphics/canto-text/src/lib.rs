//! Mapping shaped text to caret positions, hit tests and visual selections.
pub use canto_vector::Glyph;
use std::ops::Range;
use unicode_segmentation::UnicodeSegmentation;
/// Mapping between byte offsets and visual advances on a shaped line. For
/// ligatures spanning several graphemes split the cluster advance evenly.
#[derive(Default)]
pub struct LineMap {
    stops: Vec<Cell>,
}
struct Cell {
    start: usize,
    end: usize,
    left: f32,
    right: f32,
    rtl: bool,
}
impl LineMap {
    pub fn new(line: &str, metrics: &femtovg::TextMetrics) -> Self {
        if line.is_ascii() {
            return Self::directional(line, metrics, false);
        }
        let levels = unicode_bidi::ParagraphBidiInfo::new(line, None).levels;
        Self::build(line, metrics, |i| levels[i].is_rtl())
    }
    pub fn directional(line: &str, metrics: &femtovg::TextMetrics, rtl: bool) -> Self {
        Self::build(line, metrics, |_| rtl)
    }
    fn build(line: &str, metrics: &femtovg::TextMetrics, rtl_at: impl Fn(usize) -> bool) -> Self {
        // In ordinary source text one glyph corresponds to one grapheme.
        // Verify the complete mapping instead of assuming byte or glyph counts
        // imply alignment. Ligatures and reordered runs use cluster resolution.
        let glyphs = &metrics.glyphs;
        let mut stops = Vec::with_capacity(glyphs.len());
        let mut graphemes = line.grapheme_indices(true);
        for (i, g) in glyphs.iter().enumerate() {
            let Some((start, grapheme)) = graphemes.next() else {
                break;
            };
            if start != g.byte_index {
                break;
            }
            let left = g.x - g.offset_x - metrics.x;
            let next = glyphs
                .get(i + 1)
                .map_or(metrics.width(), |g| g.x - g.offset_x - metrics.x);
            stops.push(Cell {
                start,
                end: start + grapheme.len(),
                left,
                right: left + (next - left),
                rtl: rtl_at(start),
            });
        }
        if stops.len() == glyphs.len() && graphemes.next().is_none() {
            return Self { stops };
        }
        stops.clear();
        let mut boundaries: Vec<_> = line.grapheme_indices(true).map(|(i, _)| i).collect();
        if boundaries.is_empty() {
            return Self::default();
        }
        let mut clusters = Vec::<(usize, f32, f32)>::new();
        for (i, g) in metrics.glyphs.iter().enumerate() {
            let start = boundaries
                .partition_point(|b| *b <= g.byte_index)
                .saturating_sub(1);
            let left = g.x - g.offset_x - metrics.x;
            let right = metrics
                .glyphs
                .get(i + 1)
                .map_or(metrics.width(), |next| next.x - next.offset_x - metrics.x);
            if let Some(cluster) = clusters.last_mut()
                && cluster.0 == start
            {
                cluster.2 = right
            } else {
                clusters.push((start, left, right))
            }
        }
        let mut logical: Vec<_> = clusters.iter().map(|g| g.0).collect();
        logical.sort_unstable();
        logical.push(boundaries.len());
        boundaries.push(line.len());
        for (start, left, right) in clusters {
            let end = logical[logical.partition_point(|g| *g <= start)];
            let rtl = rtl_at(boundaries[start]);
            let step = (right - left) / (end - start) as f32;
            for i in start..end {
                let k = if rtl { end - 1 - (i - start) } else { i };
                let x = left + step * (i - start) as f32;
                stops.push(Cell {
                    start: boundaries[k],
                    end: boundaries[k + 1],
                    left: x,
                    right: x + step,
                    rtl,
                });
            }
        }
        Self { stops }
    }
    pub fn hit(&self, x: f32) -> usize {
        let Some(last) = self.stops.last() else {
            return 0;
        };
        for c in &self.stops {
            if x < c.left.midpoint(c.right) {
                return if c.rtl { c.end } else { c.start };
            }
            if x < c.right {
                return if c.rtl { c.start } else { c.end };
            }
        }
        if last.rtl { last.start } else { last.end }
    }
    pub fn caret(&self, byte: usize) -> f32 {
        if let Some(c) = self.stops.iter().find(|c| c.start == byte) {
            return if c.rtl { c.right } else { c.left };
        }
        self.stops
            .iter()
            .find(|c| c.end == byte)
            .map_or(0., |c| if c.rtl { c.left } else { c.right })
    }
    pub fn highlight(&self, range: Range<usize>) -> Vec<(f32, f32)> {
        let mut spans = vec![];
        let mut start = None;
        let mut end = 0.;
        for c in &self.stops {
            if c.start < range.end && c.end > range.start {
                start.get_or_insert(c.left);
                end = c.right;
            } else if let Some(x) = start.take() {
                spans.push((x, end - x))
            }
        }
        if let Some(x) = start {
            spans.push((x, end - x))
        }
        spans
    }
}

impl LineMap {
    /// Append a shaped run, shifting local byte offsets and visual coordinates.
    pub fn append_run(&mut self, run: Self, start: usize, x: f32) {
        self.stops.extend(run.stops.into_iter().map(|mut cell| {
            cell.start += start;
            cell.end += start;
            cell.left += x;
            cell.right += x;
            cell
        }));
    }

    /// Append an indivisible inline object such as a color emoji.
    pub fn append_object(&mut self, range: Range<usize>, x: f32, width: f32, rtl: bool) {
        self.stops.push(Cell {
            start: range.start,
            end: range.end,
            left: x,
            right: x + width,
            rtl,
        });
    }
}

#[test]
fn mixed_direction_offsets() {
    let mut map = LineMap::default();
    map.append_object(0..4, 0., 10., false);
    let mut rtl = LineMap::default();
    rtl.append_object(0..2, 0., 8., true);
    map.append_run(rtl, 4, 10.);
    assert_eq!(map.hit(11.), 6);
    assert_eq!(map.caret(4), 18.);
    assert_eq!(map.highlight(4..6), vec![(10., 8.)]);
}

pub use canto_vector::outline::{Coverage, DistanceField, OutlineFace, Placement, ShapedRun};

/// Font runs in visual order. Glyph clusters remain relative to each logical slice.
#[derive(Debug)]
pub struct FaceRun {
    pub face: usize,
    pub source: Range<usize>,
    pub rtl: bool,
    pub run: ShapedRun,
}
/// Keep graphemes intact during font fallback for a single paragraph.
/// If every face lacks a cluster, use the primary face's missing-glyph marker.
pub fn shape_paragraph(faces: &[OutlineFace<'_>], text: &str, px: f32) -> Option<Vec<FaceRun>> {
    if faces.is_empty() || !px.is_finite() || px <= 0. || px > 4096. || text.contains(['\r', '\n'])
    {
        return None;
    }
    if text.is_empty() {
        return Some(Vec::new());
    }
    let bidi = unicode_bidi::ParagraphBidiInfo::new(text, None);
    let levels = bidi.reordered_levels(0..text.len());
    let mut groups: Vec<(usize, Range<usize>, unicode_bidi::Level)> = Vec::new();
    for (offset, g) in text.grapheme_indices(true) {
        let face = faces
            .iter()
            .position(|f| {
                g.chars()
                    .all(|c| matches!(c, '\u{200d}' | '\u{fe0e}' | '\u{fe0f}') || f.supports(c))
            })
            .unwrap_or(0);
        if let Some((prev, range, level)) = groups.last_mut()
            && *prev == face
            && *level == levels[offset]
        {
            range.end += g.len();
        } else {
            groups.push((face, offset..offset + g.len(), levels[offset]));
        }
    }
    let logical: Vec<_> = groups.iter().map(|(_, _, level)| *level).collect();
    unicode_bidi::ParagraphBidiInfo::reorder_visual(&logical)
        .into_iter()
        .map(|i| {
            let (face, source, level) = &groups[i];
            let rtl = level.is_rtl();
            Some(FaceRun {
                face: *face,
                source: source.clone(),
                rtl,
                run: faces[*face].shape_direction(&text[source.clone()], px, Some(rtl))?,
            })
        })
        .collect()
}

/// A bounded MRU of short shaped runs. Owning the face makes stale font
/// handles impossible. Create a new cache when changing the font or axes.
pub struct ShapeCache<'a> {
    face: OutlineFace<'a>,
    limit: usize,
    entries: std::collections::VecDeque<(String, u32, std::sync::Arc<ShapedRun>)>,
}
impl<'a> ShapeCache<'a> {
    pub fn new(face: OutlineFace<'a>, limit: usize) -> Self {
        Self {
            face,
            limit: limit.min(1024),
            entries: Default::default(),
        }
    }
    pub fn face(&self) -> &OutlineFace<'a> {
        &self.face
    }
    pub fn shape(&mut self, text: &str, px: f32) -> Option<std::sync::Arc<ShapedRun>> {
        let key = px.to_bits();
        if let Some(i) = self
            .entries
            .iter()
            .position(|(s, k, _)| *k == key && s == text)
        {
            let entry = self.entries.remove(i)?;
            let hit = entry.2.clone();
            self.entries.push_front(entry);
            return Some(hit);
        }
        let run = std::sync::Arc::new(self.face.shape(text, px)?);
        if self.limit > 0 && text.len() <= 4096 && run.glyphs.len() <= 4096 {
            if self.entries.len() >= self.limit {
                self.entries.pop_back();
            }
            self.entries.push_front((text.to_owned(), key, run.clone()));
        }
        Some(run)
    }
}
