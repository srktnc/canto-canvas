//! Canvas-based node editor and plots. Coordinates are logical pixels.
use canto_events::Pointer;
use canto_paint::{Align, Canvas, Color, Paint, Path, Rect};
fn contains(r: Rect, (x, y): (f32, f32)) -> bool {
    x >= r.x && y >= r.y && x < r.x + r.w && y < r.y + r.h
}
use std::{
    collections::{BTreeMap, BTreeSet},
    f32::consts::TAU,
};
mod index;
pub use index::GraphIndex;
pub struct Node {
    pub title: String,
    pub at: [f32; 2],
}
#[derive(Clone, Copy)]
enum Drag {
    Move(u64, [f32; 2]),
    Link(u64),
    Pan([f32; 2]),
}
/// A directed graph with one input and one fan-out port per node.
pub struct Graph {
    pub nodes: BTreeMap<u64, Node>,
    selection: BTreeSet<u64>,
    links: BTreeMap<u64, u64>,
    zoom: f32,
    pan: [f32; 2],
    drag: Option<Drag>,
    cursor: [f32; 2],
}
impl Default for Graph {
    fn default() -> Self {
        Self {
            nodes: BTreeMap::new(),
            selection: BTreeSet::new(),
            links: BTreeMap::new(),
            zoom: 1.,
            pan: [0.; 2],
            cursor: [0.; 2],
            drag: None,
        }
    }
}
fn distance(a: [f32; 2], b: [f32; 2]) -> f32 {
    (a[0] - b[0]).hypot(a[1] - b[1])
}
fn stroke(c: &mut Canvas, p: &Path, ink: Color, w: f32) {
    let mut paint = Paint::color(ink);
    paint.set_line_width(w);
    c.vg.stroke_path(p, &paint);
}
fn wire(c: &mut Canvas, viewport: Rect, a: [f32; 2], b: [f32; 2]) {
    let d = ((a[0] - b[0]).abs() * 0.45).max(45.);
    // The cubic stays inside the convex hull of its four control points.
    if a[0].min(b[0] - d) > viewport.x + viewport.w
        || (a[0] + d).max(b[0]) < viewport.x
        || a[1].min(b[1]) > viewport.y + viewport.h
        || a[1].max(b[1]) < viewport.y
    {
        return;
    }
    let mut p = Path::new();
    p.move_to(a[0], a[1]);
    p.bezier_to(a[0] + d, a[1], b[0] - d, b[1], b[0], b[1]);
    stroke(c, &p, Color::hex("b4a2ff"), 2.5);
}
impl Graph {
    pub fn connect(&mut self, from: u64, to: u64) -> bool {
        if !self.nodes.contains_key(&from) || !self.nodes.contains_key(&to) {
            return false;
        }
        let mut parent = from;
        loop {
            if parent == to {
                return false;
            }
            match self.links.get(&parent) {
                None => break,
                Some(p) => parent = *p,
            }
        }
        self.links.insert(to, from);
        true
    }
    pub fn source(&self, to: u64) -> Option<u64> {
        self.links.get(&to).copied()
    }
    pub fn remove(&mut self, id: u64) {
        self.selection.remove(&id);
        self.nodes.remove(&id);
        self.links.retain(|&k, v| k != id && *v != id);
        self.drag = None
    }
    /// Map a viewport-relative position to graph coordinates.
    pub fn local(&self, [x, y]: [f32; 2]) -> [f32; 2] {
        [(x - self.pan[0]) / self.zoom, (y - self.pan[1]) / self.zoom]
    }
    pub fn zoom_at(&mut self, at: [f32; 2], factor: f32) {
        let p = self.local(at);
        self.zoom = (self.zoom * factor).clamp(0.25, 4.);
        self.pan = [at[0] - p[0] * self.zoom, at[1] - p[1] * self.zoom];
    }
    pub fn selected(&self) -> impl Iterator<Item = u64> + '_ {
        self.selection
            .iter()
            .copied()
            .filter(|id| self.nodes.contains_key(id))
    }
    /// Select nodes intersecting a viewport-relative marquee.
    pub fn select_rect(&mut self, r: Rect, extend: bool) {
        if !extend {
            self.selection.clear()
        }
        let [x, y] = self.local([r.x, r.y]);
        let [u, v] = self.local([r.x + r.w, r.y + r.h]);
        self.selection
            .extend(self.nodes.iter().filter_map(|(&id, node)| {
                let [a, b] = node.at;
                (a <= x.max(u) && a + 150. >= x.min(u) && b <= y.max(v) && b + 72. >= y.min(v))
                    .then_some(id)
            }));
    }
    pub fn pointer(&mut self, at: [f32; 2], phase: Pointer) {
        let p = self.local(at);
        self.cursor = p;
        match phase {
            Pointer::Down => {
                for (&id, node) in self.nodes.iter().rev() {
                    let [x, y] = node.at;
                    if distance(p, [x + 150., y + 36.]) <= 10. {
                        self.drag = Some(Drag::Link(id));
                        return;
                    }
                    if distance(p, [x, y + 36.]) <= 10. {
                        self.links.remove(&id);
                        return;
                    }
                    if contains(Rect::new(x, y, 150., 72.), (p[0], p[1])) {
                        if !self.selection.contains(&id) {
                            self.selection.clear();
                            self.selection.insert(id);
                        }
                        self.drag = Some(Drag::Move(id, [p[0] - x, p[1] - y]));
                        return;
                    }
                }
                self.selection.clear();
                self.drag = Some(Drag::Pan([at[0] - self.pan[0], at[1] - self.pan[1]]));
            }
            Pointer::Move => match self.drag {
                Some(Drag::Pan([x, y])) => self.pan = [at[0] - x, at[1] - y],
                Some(Drag::Move(id, [x, y])) => {
                    if let Some(n) = self.nodes.get(&id) {
                        let delta = [p[0] - x - n.at[0], p[1] - y - n.at[1]];
                        for key in &self.selection {
                            if let Some(node) = self.nodes.get_mut(key) {
                                node.at[0] += delta[0];
                                node.at[1] += delta[1];
                            }
                        }
                    }
                }
                _ => (),
            },
            Pointer::Up => {
                if let Some(Drag::Link(start)) = self.drag.take()
                    && let Some((&end, _)) = self
                        .nodes
                        .iter()
                        .rev()
                        .find(|(_, n)| distance(p, [n.at[0], n.at[1] + 36.]) <= 12.)
                {
                    self.connect(start, end);
                }
            }
        }
    }
    /// Keep an immutable index while panning or inspecting a large graph.
    pub fn index(&self) -> GraphIndex<'_> {
        GraphIndex::new(self)
    }
    pub fn draw(&self, c: &mut Canvas, r: Rect) {
        self.draw_offset(c, r, [0., 0.])
    }
    /// Draw with a temporary pan in logical pixels.
    pub fn draw_offset(&self, c: &mut Canvas, r: Rect, offset: [f32; 2]) {
        self.draw_region(c, r, offset, self.links.iter(), self.nodes.iter())
    }
    fn draw_region<'a>(
        &'a self,
        c: &mut Canvas,
        r: Rect,
        offset: [f32; 2],
        links: impl Iterator<Item = (&'a u64, &'a u64)>,
        nodes: impl Iterator<Item = (&'a u64, &'a Node)>,
    ) {
        c.vg.save();
        c.vg.intersect_scissor(r.x, r.y, r.w, r.h);
        c.vg.translate(r.x + self.pan[0] + offset[0], r.y + self.pan[1] + offset[1]);
        c.vg.scale(self.zoom, self.zoom);
        let [left, top] = self.local([-offset[0], -offset[1]]);
        let viewport =
            Rect::new(left, top, r.w / self.zoom, r.h / self.zoom).inset(-2. - 2. / self.zoom);
        for (&end, &start) in links {
            if let (Some(a), Some(b)) = (self.nodes.get(&start), self.nodes.get(&end)) {
                wire(
                    c,
                    viewport,
                    [a.at[0] + 150., a.at[1] + 36.],
                    [b.at[0], b.at[1] + 36.],
                )
            }
        }
        if let Some(Drag::Link(k)) = self.drag
            && let Some(a) = self.nodes.get(&k)
        {
            wire(c, viewport, [a.at[0] + 150., a.at[1] + 36.], self.cursor)
        }
        for (&id, node) in nodes {
            let [x, y] = node.at;
            if x + 156. < viewport.x
                || y + 72. < viewport.y
                || x - 6. > viewport.x + viewport.w
                || y > viewport.y + viewport.h
            {
                continue;
            }
            let r = Rect::new(x, y, 150., 72.);
            if self.selection.contains(&id) {
                c.rect(r.inset(-2.), 14., &Paint::color(Color::hex("b4a2ff")))
            }
            c.rect(r, 12., &Paint::color(Color::hex("37324e")));
            c.vg.save();
            c.vg.intersect_scissor(x + 9., y, 132., 72.);
            c.text(
                r,
                &node.title,
                c.font(Color::white(), 15., 540., false),
                Align::Center,
            );
            c.vg.restore();
            c.dot(x, y + 36., 6., Color::hex("7eccfa"));
            c.dot(x + 150., y + 36., 6., Color::hex("f6b593"));
        }
        c.vg.restore()
    }
}

/// Scale each channel into the plot rectangle. Candle values are [open, high, low, close].
pub enum Plot<'a> {
    Line(&'a [f32]),
    Bars(&'a [f32]),
    Pie(&'a [f32]),
    Radar(&'a [f32]),
    Candles(&'a [[f32; 4]]),
}
// Preserve first, last and both extrema in temporal order in each column.
// Keep raw values for hit testing and measurements.
fn line_samples(values: &[f32], columns: usize, mut emit: impl FnMut(usize, f32)) {
    if columns == 0 {
        return;
    }
    if values.len() <= columns.saturating_mul(4) {
        for (i, &value) in values.iter().enumerate() {
            emit(i, value)
        }
        return;
    }
    let width = values.len().div_ceil(columns);
    for (bucket, chunk) in values.chunks(width).enumerate() {
        let (mut low, mut high) = (0, 0);
        for i in 1..chunk.len() {
            if chunk[i] < chunk[low] {
                low = i
            }
            if chunk[i] > chunk[high] {
                high = i
            }
        }
        let mut previous = None;
        for i in [0, low.min(high), low.max(high), chunk.len() - 1] {
            if previous != Some(i) {
                emit(bucket * width + i, chunk[i]);
                previous = Some(i);
            }
        }
    }
}
impl Plot<'_> {
    /// Nearest source sample for an equally spaced line, even at reduced detail.
    pub fn line_at(&self, r: Rect, x: f32) -> Option<(usize, f32)> {
        let Self::Line(values) = self else {
            return None;
        };
        if !(r.w > 0. && x >= r.x && x <= r.x + r.w) {
            return None;
        }
        let last = values.len().checked_sub(1)?;
        let i = (((x - r.x) / r.w * last as f32).round() as usize).min(last);
        values[i].is_finite().then_some((i, values[i]))
    }
    pub fn draw(&self, c: &mut Canvas, r: Rect, ink: Color) {
        let values = match self {
            Self::Line(v) | Self::Bars(v) | Self::Pie(v) | Self::Radar(v) => *v,
            Self::Candles(v) => v.as_flattened(),
        };
        if values.is_empty() || values.iter().any(|n| !n.is_finite()) {
            return;
        }
        let lo = values.iter().copied().fold(0., f32::min);
        let hi = values.iter().copied().fold(0., f32::max);
        let y = |v| r.y + r.h * (1. - (v - lo) / (hi - lo).max(f32::EPSILON));
        let n = values.len() as f32;
        let (cx, cy) = r.center();
        let radius = r.w.min(r.h) * 0.5;
        let mut p = Path::new();
        match self {
            Self::Line(v) => {
                let [a, b, ..] = c.vg.transform().0;
                let columns = (r.w * a.hypot(b)).ceil().max(1.) as usize;
                line_samples(v, columns, |i, f| {
                    let x = r.x + i as f32 * r.w / (n - 1.).max(1.);
                    if i == 0 {
                        p.move_to(x, y(f))
                    } else {
                        p.line_to(x, y(f))
                    }
                });
                stroke(c, &p, ink, 2.);
            }
            Self::Bars(v) => {
                for (i, &f) in v.iter().enumerate() {
                    let w = r.w / n;
                    c.rect(
                        Rect::new(
                            r.x + (i as f32 + 0.1) * w,
                            y(0.).min(y(f)),
                            w * 0.8,
                            (y(0.) - y(f)).abs(),
                        ),
                        3.,
                        &Paint::color(ink),
                    )
                }
            }
            Self::Pie(v) => {
                let total: f32 = v.iter().map(|x| x.max(0.)).sum();
                if total <= 0. {
                    return;
                }
                let mut start = 0.;
                for (i, &f) in v.iter().enumerate() {
                    if f <= 0. {
                        continue;
                    }
                    let end = start + f / total * TAU;
                    let mut pie = Path::new();
                    pie.move_to(cx, cy);
                    for j in 0..=64 {
                        let a = start + (end - start) * j as f32 / 64.;
                        pie.line_to(cx + radius * a.cos(), cy + radius * a.sin())
                    }
                    pie.close();
                    c.vg.fill_path(
                        &pie,
                        &Paint::color(Color::hsl((0.7 + i as f32 * 0.14) % 1., 0.65, 0.67)),
                    );
                    start = end;
                }
            }
            Self::Radar(v) => {
                for (i, &f) in v.iter().enumerate() {
                    let a = TAU * i as f32 / n;
                    let len = radius * (f - lo) / (hi - lo).max(f32::EPSILON);
                    let (x, y) = (cx + len * a.cos(), cy + len * a.sin());
                    if i == 0 {
                        p.move_to(x, y)
                    } else {
                        p.line_to(x, y)
                    }
                }
                p.close();
                let mut fill = ink;
                fill.a = 0.3;
                c.vg.fill_path(&p, &Paint::color(fill));
                stroke(c, &p, ink, 2.);
            }
            Self::Candles(v) => {
                for (i, &[open, high, low, close]) in v.iter().enumerate() {
                    let w = r.w / v.len() as f32;
                    let x = r.x + (i as f32 + 0.5) * w;
                    let color = if open <= close {
                        ink
                    } else {
                        Color::hex("f48284")
                    };
                    let mut wick = Path::new();
                    wick.move_to(x, y(low));
                    wick.line_to(x, y(high));
                    stroke(c, &wick, color, 1.);
                    c.rect(
                        Rect::new(
                            x - w * 0.28,
                            y(open.max(close)),
                            w * 0.56,
                            (y(close) - y(open)).abs().max(1.),
                        ),
                        1.,
                        &Paint::color(color),
                    )
                }
            }
        }
    }
}
#[test]
fn ports_connect_and_cycles_are_rejected() {
    let mut g = Graph::default();
    for i in 0..3 {
        g.nodes.insert(
            i,
            Node {
                title: i.to_string(),
                at: [i as f32 * 200., 0.],
            },
        );
    }
    g.pointer([150., 36.], Pointer::Down);
    g.pointer([200., 36.], Pointer::Up);
    assert_eq!(g.source(1), Some(0));
    assert!(g.connect(1, 2));
    assert!(!g.connect(2, 0));
    g.zoom_at([10., 50.], 2.);
    assert_eq!(g.local([10., 50.]), [10., 50.]);
    g.remove(1);
    assert_eq!(g.source(2), None);
}

#[test]
fn marquee_moves_a_zoomed_group() {
    let mut g = Graph::default();
    for i in 0..3 {
        g.nodes.insert(
            i,
            Node {
                at: [200. * i as f32, 0.],
                title: i.to_string(),
            },
        );
    }
    g.zoom_at([0., 0.], 2.);
    g.select_rect(Rect::new(600., 100., -550., -50.), false);
    assert_eq!(g.selected().collect::<Vec<_>>(), [0, 1]);
    g.pointer([80., 60.], Pointer::Down);
    g.pointer([120., 80.], Pointer::Move);
    g.pointer([120., 80.], Pointer::Up);
    assert_eq!(g.nodes[&0].at, [20., 10.]);
    assert_eq!(g.nodes[&1].at, [220., 10.]);
    assert_eq!(g.nodes[&2].at, [400., 0.]);
}

#[test]
#[ignore = "requires a GPU"]
fn offscreen_ports_can_still_cross_the_clip() {
    use canto_gpu::{Gpu, read_rgba};
    use canto_paint::viewport;
    let (gpu, _) = Gpu::new(&wgpu::Instance::default(), None);
    let mut c = Canvas::new(&gpu);
    let target = viewport(&gpu, &mut c, "wires", 100, 72).unwrap();
    let mut graph = Graph::default();
    for (i, x) in [(0, -250.), (1, 200.)] {
        graph.nodes.insert(
            i,
            Node {
                at: [x, 0.],
                title: String::new(),
            },
        );
    }
    assert!(graph.connect(0, 1));
    c.frame(&gpu, &target, 1., |c, r| graph.draw(c, r));
    let data = read_rgba(&gpu, &target).unwrap();
    assert!(data[(36 * 100 + 50) * 4] > 100);
}

#[test]
fn dense_lines_preserve_extrema_and_raw_picking() {
    let mut values = vec![0.; 10001];
    values[104] = 13.;
    values[106] = -8.;
    let mut samples = vec![];
    line_samples(&values, 100, |i, v| samples.push((i, v)));
    assert!(samples.len() <= 400);
    assert!(samples.windows(2).all(|p| p[0].0 < p[1].0));
    assert!(samples.contains(&(104, 13.)) && samples.contains(&(106, -8.)));
    assert_eq!(samples.last().unwrap().0, 10000);
    let plot = Plot::Line(&values);
    let bounds = Rect::new(0., 0., 100., 100.);
    assert_eq!(plot.line_at(bounds, 1.05), Some((105, 0.)));
    assert_eq!(plot.line_at(bounds, 101.), None);
}

impl Graph {
    /// Insert an isolated node in an existing wire. Validate both endpoints
    /// before changing either connection.
    pub fn insert_on_wire(&mut self, destination: u64, node: u64) -> bool {
        let Some(source) = self.source(destination) else {
            return false;
        };
        if !self.nodes.contains_key(&node)
            || !self.nodes.contains_key(&destination)
            || !self.nodes.contains_key(&source)
            || self.links.contains_key(&node)
            || self.links.values().any(|&n| n == node)
        {
            return false;
        }
        self.links.insert(node, source);
        self.links.insert(destination, node);
        true
    }
    pub fn disconnect(&mut self, destination: u64) -> Option<u64> {
        self.links.remove(&destination)
    }
}
#[test]
fn wire_insert_rejects_attached_nodes_atomically() {
    let mut g = Graph::default();
    for i in 1..=3 {
        g.nodes.insert(
            i,
            Node {
                title: String::new(),
                at: [0.; 2],
            },
        );
    }
    assert!(g.connect(1, 2));
    assert!(!g.insert_on_wire(2, 1));
    assert!(g.insert_on_wire(2, 3));
    assert_eq!(g.source(3), Some(1));
    assert_eq!(g.disconnect(2), Some(3));
}
