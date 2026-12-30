//! Compare indexed, line-aligned pieces against Ropey on LF-normalized text.
use ropey::Rope;
use std::{hint::black_box, ops::Range, time::Instant};
trait Store {
    fn edit(&mut self, r: Range<usize>, s: &str);
    fn read(&self, row: usize) -> usize;
    fn content(&self) -> String;
}
impl Store for Rope {
    fn edit(&mut self, r: Range<usize>, s: &str) {
        let i = self.byte_to_char(r.start);
        if !r.is_empty() {
            self.remove(i..self.byte_to_char(r.end));
        }
        if !s.is_empty() {
            self.insert(i, s);
        }
    }
    fn read(&self, row: usize) -> usize {
        let line = self.line(row);
        if let Some(s) = line.as_str() {
            black_box(s).len()
        } else {
            black_box(line.to_string()).len()
        }
    }
    fn content(&self) -> String {
        self.to_string()
    }
}
struct Pieces {
    arena: String,
    lines: Vec<Range<usize>>,
    // Logical byte starts, lazily shifted inside blocks of 256 lines.
    base: Vec<usize>,
    local: Vec<usize>,
}
impl Pieces {
    fn new(s: &str) -> Self {
        let mut t = Self {
            arena: s.into(),
            lines: vec![],
            base: vec![],
            local: vec![],
        };
        let mut pos = 0;
        for l in s.split('\n') {
            t.lines.push(pos..pos + l.len());
            pos += l.len() + 1;
        }
        t.index(0);
        t
    }
    fn index(&mut self, row: usize) {
        let block = row / 256;
        let mut pos = self.base.get(block).copied().unwrap_or_default();
        self.local.truncate(block * 256);
        self.base.truncate(block);
        for line in &self.lines[block * 256..] {
            if self.local.len().is_multiple_of(256) {
                self.base.push(pos);
            }
            self.local.push(pos - self.base.last().unwrap());
            pos += line.len() + 1;
        }
    }
    fn locate(&self, p: usize) -> (usize, usize) {
        let b = self.base.partition_point(|&x| x <= p) - 1;
        let off = p - self.base[b];
        let end = self.lines.len().min((b + 1) * 256);
        let row = b * 256 + self.local[b * 256..end].partition_point(|&x| x <= off) - 1;
        (row, off - self.local[row])
    }
}
impl Store for Pieces {
    fn edit(&mut self, r: Range<usize>, s: &str) {
        let (a, x) = self.locate(r.start);
        let (b, y) = self.locate(r.end);
        let start = self.arena.len();
        self.arena
            .extend_from_within(self.lines[a].start..self.lines[a].start + x);
        self.arena.push_str(s);
        self.arena
            .extend_from_within(self.lines[b].start + y..self.lines[b].end);
        if a == b && !s.contains('\n') {
            self.lines[a] = start..self.arena.len();
            let end = self.lines.len().min((a / 256 + 1) * 256);
            for n in self.local[a + 1..end]
                .iter_mut()
                .chain(&mut self.base[a / 256 + 1..])
            {
                *n = *n - r.len() + s.len();
            }
        } else {
            let mut pos = start;
            self.lines.splice(
                a..=b,
                self.arena[start..].split('\n').map(|l| {
                    let begin = pos;
                    pos += l.len() + 1;
                    begin..pos - 1
                }),
            );
            self.index(a);
        }
    }
    fn read(&self, row: usize) -> usize {
        black_box(&self.arena[self.lines[row].clone()]).len() + 1
    }
    fn content(&self) -> String {
        self.lines
            .iter()
            .map(|r| &self.arena[r.clone()])
            .collect::<Vec<_>>()
            .join("\n")
    }
}
fn run(
    mut store: impl Store,
    src: &str,
    name: &str,
    count: usize,
    width: usize,
    case: &str,
    round: usize,
) {
    let mut samples = Vec::new();
    let mut sum = 0;
    for i in 0..520 {
        let row = if case == "middle" {
            count / 2
        } else {
            (i * 6173) % (count - 31)
        };
        let p = row * width + 4;
        let insert = if case == "newline" || (case == "editing" && i % 40 == 0) {
            "\n"
        } else {
            "ş"
        };
        let start = Instant::now();
        store.edit(p..p, insert);
        if case == "editing" {
            for j in row..row + 30 {
                sum += store.read(j);
            }
        }
        store.edit(p..p + insert.len(), "");
        if i >= 20 {
            samples.push(start.elapsed().as_nanos());
        }
    }
    black_box(sum);
    assert_eq!(store.content(), src);
    let total: u128 = samples.iter().sum();
    samples.sort_unstable();
    println!(
        "{round},{count},{case},{name},{},{},{}",
        samples[249],
        samples[474],
        total / 500
    );
}
fn main() {
    println!("round,lines,case,store,p50_ns,p95_ns,mean_ns");
    let line = "let title = \"İstanbul\"; // editor\n";
    for count in [10000, 100000] {
        let src = line.repeat(count);
        for case in ["middle", "scattered", "newline", "editing"] {
            for n in 0..6 {
                for i in [n % 2, 1 - n % 2] {
                    if i == 0 {
                        run(
                            Pieces::new(&src),
                            &src,
                            "pieces",
                            count,
                            line.len(),
                            case,
                            n,
                        );
                    } else {
                        run(
                            Rope::from_str(&src),
                            &src,
                            "rope",
                            count,
                            line.len(),
                            case,
                            n,
                        );
                    }
                }
            }
        }
    }
}
