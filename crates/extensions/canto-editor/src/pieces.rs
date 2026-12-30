//! Line-aligned piece table. Original bytes and appended line replacements
//! share an arena. References are offsets, so an arena growth cannot break them.
use std::{ops::Range, sync::OnceLock};

const BLOCK: usize = 256;

struct Block {
    row: usize,
    byte: usize,
    spans: Vec<Range<usize>>,
    offsets: Vec<usize>,
}

impl Block {
    fn new(row: usize, byte: usize, spans: Vec<Range<usize>>) -> Self {
        let mut offset = 0;
        let offsets = spans
            .iter()
            .map(|s| {
                let start = offset;
                offset += s.len() + 1;
                start
            })
            .collect();
        Self {
            row,
            byte,
            spans,
            offsets,
        }
    }
    fn end(&self) -> usize {
        self.byte + self.offsets.last().unwrap() + self.spans.last().unwrap().len()
    }
}

pub(super) struct Pieces {
    arena: String,
    blocks: Vec<Block>,
    flat: OnceLock<String>,
}

impl Pieces {
    pub fn new(arena: String) -> Self {
        let mut blocks = Vec::new();
        let mut spans = Vec::with_capacity(BLOCK);
        let mut pos = 0;
        for line in arena.split('\n') {
            let end = pos + line.len();
            spans.push(pos..end);
            pos = end + 1;
            if spans.len() == BLOCK {
                blocks.push(Block::new(blocks.len() * BLOCK, spans[0].start, spans));
                spans = Vec::with_capacity(BLOCK);
            }
        }
        if !spans.is_empty() {
            blocks.push(Block::new(blocks.len() * BLOCK, spans[0].start, spans));
        }
        Self {
            arena,
            blocks,
            flat: OnceLock::new(),
        }
    }
    pub fn len(&self) -> usize {
        self.blocks.last().unwrap().end()
    }
    pub fn rows(&self) -> usize {
        let b = self.blocks.last().unwrap();
        b.row + b.spans.len()
    }
    fn block(&self, row: usize) -> &Block {
        let last = self.blocks.last().unwrap();
        if row >= last.row {
            return last;
        }
        &self.blocks[self.blocks.partition_point(|b| b.row <= row) - 1]
    }
    pub fn line(&self, row: usize) -> &str {
        let b = self.block(row);
        &self.arena[b.spans[row - b.row].clone()]
    }
    pub fn range(&self, row: usize) -> Range<usize> {
        let b = self.block(row);
        let index = row - b.row;
        let start = b.byte + b.offsets[index];
        start..start + b.spans[index].len()
    }
    fn locate(&self, pos: usize) -> (usize, usize, usize) {
        let last = self.blocks.last().unwrap();
        let at = last.byte + last.offsets.last().unwrap();
        if pos >= at {
            return (self.blocks.len() - 1, last.spans.len() - 1, pos - at);
        }
        let i = self.blocks.partition_point(|b| b.byte <= pos) - 1;
        let b = &self.blocks[i];
        let j = b.offsets.partition_point(|&x| x <= pos - b.byte) - 1;
        (i, j, pos - b.byte - b.offsets[j])
    }
    pub fn row_at(&self, pos: usize) -> usize {
        let (i, j, _) = self.locate(pos);
        self.blocks[i].row + j
    }
    fn collect(&self) -> String {
        let mut text = String::with_capacity(self.len());
        for b in &self.blocks {
            for (i, span) in b.spans.iter().enumerate() {
                if b.row + i != 0 {
                    text.push('\n');
                }
                text.push_str(&self.arena[span.clone()]);
            }
        }
        text
    }
    pub fn text(&self) -> &str {
        self.flat.get_or_init(|| self.collect())
    }
    pub fn slice(&self, r: Range<usize>) -> &str {
        if r.is_empty() {
            return "";
        }
        let (i, j, x) = self.locate(r.start);
        let span = &self.blocks[i].spans[j];
        if x + r.len() <= span.len() {
            return &self.arena[span.start + x..span.start + x + r.len()];
        }
        if r.len() == 1 && x == span.len() {
            return "\n";
        }
        &self.text()[r]
    }
    pub fn splice(&mut self, r: Range<usize>, s: &str) {
        self.flat.take();
        // The final piece owns the arena suffix when no newer edit follows
        // it. No other live span can reference those bytes.
        let last = self.blocks.last_mut().unwrap();
        let start = last.byte + last.offsets.last().unwrap();
        let tail = last.spans.last_mut().unwrap();
        if r.start >= start && tail.end == self.arena.len() && !s.contains('\n') {
            self.arena.replace_range(
                tail.start + (r.start - start)..tail.start + (r.end - start),
                s,
            );
            tail.end = self.arena.len();
            return;
        }
        let (a, x, left) = self.locate(r.start);
        let (b, y, right) = if r.is_empty() {
            (a, x, left)
        } else {
            self.locate(r.end)
        };
        let first = self.blocks[a].spans[x].clone();
        let last = self.blocks[b].spans[y].clone();
        let start = self.arena.len();
        self.arena
            .extend_from_within(first.start..first.start + left);
        self.arena.push_str(s);
        self.arena.extend_from_within(last.start + right..last.end);
        if a == b && x == y && !s.contains('\n') {
            let block = &mut self.blocks[a];
            block.spans[x] = start..self.arena.len();
            for n in &mut block.offsets[x + 1..] {
                *n = *n - r.len() + s.len();
            }
            for block in &mut self.blocks[a + 1..] {
                block.byte = block.byte - r.len() + s.len();
            }
        } else {
            // Repack the touched blocks only. Merge a neighbour when a
            // deletion leaves a small block to avoid accumulating tiny blocks.
            let mut spans = self.blocks[a].spans[..x].to_vec();
            let mut pos = start;
            for line in self.arena[start..].split('\n') {
                spans.push(pos..pos + line.len());
                pos += line.len() + 1;
            }
            spans.extend_from_slice(&self.blocks[b].spans[y + 1..]);
            let mut end = b + 1;
            if spans.len() < BLOCK / 2 && end < self.blocks.len() {
                spans.extend_from_slice(&self.blocks[end].spans);
                end += 1;
            }
            let mut row = self.blocks[a].row;
            let mut byte = self.blocks[a].byte;
            let chunks = spans.len().div_ceil(BLOCK);
            let size = spans.len().div_ceil(chunks);
            let replacement = spans.chunks(size).map(|part| {
                let block = Block::new(row, byte, part.to_vec());
                row += part.len();
                byte = block.end() + 1;
                block
            });
            self.blocks.splice(a..end, replacement);
            for block in &mut self.blocks[a + chunks..] {
                block.row = row;
                block.byte = byte;
                row += block.spans.len();
                byte = block.end() + 1;
            }
        }
        if self.arena.len() > self.len().saturating_mul(2).saturating_add(1024 * 1024) {
            *self = Self::new(self.collect());
        }
    }
}

#[test]
fn cross_block_splices_match_contiguous_utf8() {
    let mut expected = "şab👩‍💻c\n".repeat(1600);
    let mut p = Pieces::new(expected.clone());
    for i in 0..450 {
        let start = expected.floor_char_boundary(i * 7919 % (expected.len() + 1));
        let end = expected.ceil_char_boundary((start + i % 19).min(expected.len()));
        let value = ["", "a", "\n", "a\nβ\n", "👨‍👩‍👧‍👦", "e\u{301}"][i % 6];
        assert_eq!(p.slice(start..end), &expected[start..end]);
        p.splice(start..end, value);
        expected.replace_range(start..end, value);
        assert_eq!(p.len(), expected.len());
        assert_eq!(p.text(), expected);
        if i % 20 == 0 {
            let mut pos = 0;
            for (row, line) in expected.split('\n').enumerate() {
                assert_eq!(p.row_at(pos), row);
                assert_eq!(p.range(row), pos..pos + line.len());
                assert_eq!(p.line(row), line);
                pos += line.len() + 1;
            }
        }
    }
    p.splice(0..p.len(), "");
    assert_eq!(p.rows(), 1);
    assert_eq!(p.line(0), "");
}

#[test]
fn large_document_history_and_promotion() {
    let source = "hello\n".repeat(25000);
    let mut d = super::Document::new("é", true);
    d.insert(&source);
    assert!(d.pieces.is_some());
    d.move_to(255 * 6 + 5, false);
    d.delete(true);
    assert_eq!(d.line(255), "hellohello");
    d.undo();
    assert_eq!(d.text(), format!("{source}é"));
    d.undo();
    assert_eq!(d.text(), "é");
    d.redo();
    d.redo();
    assert_eq!(d.line(255), "hellohello");
}

#[test]
fn range_reads_do_not_flatten_the_document() {
    let source = "α\n\nβ\n".repeat(25000);
    let mut doc = super::Document::new(&source, true);
    let mut out = String::new();
    assert!(doc.append_range(0..source.len(), &mut out));
    assert_eq!(source, out);
    assert!(!doc.append_range(1..4, &mut out));
    assert_eq!(source, out);
    doc.replace_range(0..7, "new").unwrap();
    assert!(doc.pieces.as_ref().unwrap().flat.get().is_none());
}
