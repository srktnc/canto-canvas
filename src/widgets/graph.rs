//! Canvas-based node editor and plots. Coordinates are logical pixels.
use super::*;
use std::{collections::BTreeMap, f32::consts::TAU};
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
fn wire(c: &mut Canvas, a: [f32; 2], b: [f32; 2]) {
    let d = ((a[0] - b[0]).abs() * 0.45).max(45.);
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
        self.nodes.remove(&id);
        self.links.retain(|&k, v| k != id && *v != id);
        self.drag = None
    }
    fn local(&self, [x, y]: [f32; 2]) -> [f32; 2] {
        [(x - self.pan[0]) / self.zoom, (y - self.pan[1]) / self.zoom]
    }
    pub fn zoom_at(&mut self, at: [f32; 2], factor: f32) {
        let p = self.local(at);
        self.zoom = (self.zoom * factor).clamp(0.25, 4.);
        self.pan = [at[0] - p[0] * self.zoom, at[1] - p[1] * self.zoom];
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
                        self.drag = Some(Drag::Move(id, [p[0] - x, p[1] - y]));
                        return;
                    }
                }
                self.drag = Some(Drag::Pan([at[0] - self.pan[0], at[1] - self.pan[1]]));
            }
            Pointer::Move => match self.drag {
                Some(Drag::Pan([x, y])) => self.pan = [at[0] - x, at[1] - y],
                Some(Drag::Move(id, [x, y])) => {
                    if let Some(n) = self.nodes.get_mut(&id) {
                        n.at = [p[0] - x, p[1] - y]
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
    pub fn draw(&self, c: &mut Canvas, r: Rect) {
        c.vg.save();
        c.vg.intersect_scissor(r.x, r.y, r.w, r.h);
        c.vg.translate(r.x + self.pan[0], r.y + self.pan[1]);
        c.vg.scale(self.zoom, self.zoom);
        for (end, start) in &self.links {
            if let (Some(a), Some(b)) = (self.nodes.get(start), self.nodes.get(end)) {
                wire(c, [a.at[0] + 150., a.at[1] + 36.], [b.at[0], b.at[1] + 36.])
            }
        }
        if let Some(Drag::Link(k)) = self.drag
            && let Some(a) = self.nodes.get(&k)
        {
            wire(c, [a.at[0] + 150., a.at[1] + 36.], self.cursor)
        }
        for node in self.nodes.values() {
            let [x, y] = node.at;
            let r = Rect::new(x, y, 150., 72.);
            c.rect(r, 12., &Paint::color(Color::hex("37324e")));
            c.text(
                r,
                &node.title,
                c.font(Color::white(), 15., 540., false),
                Align::Center,
            );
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
impl Plot<'_> {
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
                for (i, &f) in v.iter().enumerate() {
                    let x = r.x + i as f32 * r.w / (n - 1.).max(1.);
                    if i == 0 {
                        p.move_to(x, y(f))
                    } else {
                        p.line_to(x, y(f))
                    }
                }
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
