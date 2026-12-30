//! Borrow the graph so geometry and port ownership cannot change under an index.
use super::*;
use kurbo::{CubicBez, ParamCurveNearest};

#[derive(Default)]
struct Buckets {
    cells: BTreeMap<(i32, i32), Vec<u64>>,
    wide: Vec<u64>,
}

fn bucket(x: f32) -> i32 {
    (x / 512.).floor() as i32
}
impl Buckets {
    fn insert(&mut self, id: u64, lo: [f32; 2], hi: [f32; 2]) {
        let [x, y] = lo.map(bucket);
        let [u, v] = hi.map(bucket);
        // A long crossing wire must not allocate one entry per screen.
        if x.abs_diff(u) > 8 || y.abs_diff(v) > 8 {
            self.wide.push(id);
            return;
        }
        for i in x..=u {
            for j in y..=v {
                self.cells.entry((i, j)).or_default().push(id);
            }
        }
    }
    fn query(&self, r: Rect) -> Vec<u64> {
        let mut ids = self.wide.clone();
        let (x, y) = (bucket(r.x), bucket(r.y));
        let (u, v) = (bucket(r.x + r.w), bucket(r.y + r.h));
        if x > u || y > v {
            return Vec::new();
        }
        if x.abs_diff(u) > 64 || y.abs_diff(v) > 64 {
            for cell in self.cells.values() {
                ids.extend(cell);
            }
        } else {
            for i in x..=u {
                for (_, cell) in self.cells.range((i, y)..=(i, v)) {
                    ids.extend(cell);
                }
            }
        }
        ids.sort_unstable();
        ids.dedup();
        ids
    }
}
/// Immutable spatial index for a static graph. Build once per geometry change.
pub struct GraphIndex<'a> {
    graph: &'a Graph,
    nodes: Buckets,
    links: Buckets,
}
impl<'a> GraphIndex<'a> {
    pub(super) fn new(graph: &'a Graph) -> Self {
        let mut nodes = Buckets::default();
        let mut links = Buckets::default();
        for (&id, node) in &graph.nodes {
            let [x, y] = node.at;
            nodes.insert(id, [x - 6., y - 2.], [x + 156., y + 74.]);
            if let Some(src) = graph.source(id).and_then(|i| graph.nodes.get(&i)) {
                let a = src.at[0] + 150.;
                let b = src.at[1];
                let d = ((a - x).abs() * 0.45).max(45.);
                links.insert(
                    id,
                    [a.min(x - d), y.min(b) + 36.],
                    [x.max(a + d), y.max(b) + 36.],
                );
            }
        }
        Self {
            graph,
            nodes,
            links,
        }
    }
    /// Additional pan is in viewport logical pixels, shared with link_at.
    pub fn draw(&self, c: &mut Canvas, r: Rect, offset: [f32; 2]) {
        let g = self.graph;
        let [x, y] = g.local([-offset[0], -offset[1]]);
        let area = Rect::new(x, y, r.w / g.zoom, r.h / g.zoom).inset(-2. - 2. / g.zoom);
        g.draw_region(
            c,
            r,
            offset,
            self.links
                .query(area)
                .into_iter()
                .filter_map(|id| g.links.get_key_value(&id)),
            self.nodes
                .query(area)
                .into_iter()
                .filter_map(|id| g.nodes.get_key_value(&id)),
        );
    }
    /// Pick the nearest curve, returning (source, destination) in stable IDs.
    pub fn link_at(&self, point: [f32; 2], offset: [f32; 2], radius: f32) -> Option<(u64, u64)> {
        if !radius.is_finite() || radius < 0. {
            return None;
        }
        let g = self.graph;
        let [x, y] = g.local([point[0] - offset[0], point[1] - offset[1]]);
        let limit = radius / g.zoom;
        let mut best = f64::from(limit).powi(2);
        let mut hit = None;
        for end in self
            .links
            .query(Rect::new(x - limit, y - limit, 2. * limit, 2. * limit))
        {
            let start = g.links[&end];
            let [sx, sy] = g.nodes[&start].at;
            let [ex, ey] = g.nodes[&end].at;
            let a = sx + 150.;
            let d = ((a - ex).abs() * 0.45).max(45.);
            let p = |u: f32, v: f32| (u as f64, (v + 36.) as f64);
            let path = CubicBez::new(p(a, sy), p(a + d, sy), p(ex - d, ey), p(ex, ey));
            let dist = path.nearest((x as f64, y as f64).into(), 0.05).distance_sq;
            if dist <= best {
                best = dist;
                hit = Some((start, end));
            }
        }
        hit
    }
}
#[cfg(test)]
fn scene() -> Graph {
    let mut g = Graph::default();
    for (i, x) in [-7000., 7000., 64., 540.].into_iter().enumerate() {
        g.nodes.insert(
            i as u64,
            Node {
                at: [x, if i < 2 { 0. } else { 100. }],
                title: format!("Node {i}"),
            },
        );
    }
    assert!(g.connect(0, 1) && g.connect(2, 3));
    g
}
#[test]
fn choose_crossing_curves_at_view_offset() {
    let g = scene();
    let index = g.index();
    assert_eq!(index.link_at([0., 25.], [10., -10.], 2.), Some((0, 1)));
    assert_eq!(index.link_at([400., 100.], [0., 0.], 3.), None);
    assert_eq!(index.link_at([400., 136.], [0., 0.], 3.), Some((2, 3)));
}
#[test]
#[ignore = "requires a GPU"]
fn indexed_pan_matches_full_traversal() {
    use canto_gpu::Gpu;
    use canto_paint::viewport;
    let (gpu, _) = Gpu::new(&wgpu::Instance::default(), None);
    let mut c = Canvas::new(&gpu);
    let t = viewport(&gpu, &mut c, "graph", 600, 250).unwrap();
    let g = scene();
    let index = g.index();
    for offset in [[0., 0.], [-475., 0.], [190., 40.]] {
        let mut render = |indexed| {
            c.frame(&gpu, &t, 1., |c, r| {
                if indexed {
                    index.draw(c, r, offset)
                } else {
                    g.draw_offset(c, r, offset)
                }
            });
            canto_gpu::read_rgba(&gpu, &t).unwrap()
        };
        assert!(render(true) == render(false));
    }
}

impl GraphIndex<'_> {
    /// Topmost node body at a viewport-relative point. Port picking remains
    /// separate. Each node occupies one entry in the queried bucket.
    pub fn node_at(&self, point: [f32; 2], offset: [f32; 2]) -> Option<u64> {
        let [x, y] = self
            .graph
            .local([point[0] - offset[0], point[1] - offset[1]]);
        if !x.is_finite() || !y.is_finite() {
            return None;
        }
        let ids = self.nodes.cells.get(&(bucket(x), bucket(y)));
        ids.into_iter()
            .flatten()
            .rev()
            .find(|id| {
                let [u, v] = self.graph.nodes[id].at;
                contains(Rect::new(u, v, 150., 72.), (x, y))
            })
            .copied()
    }
}
#[test]
fn picking_obeys_paint_order_and_pan() {
    let mut g = Graph::default();
    for i in 0..100 {
        g.nodes.insert(
            i,
            Node {
                title: String::new(),
                at: [-1., 500.],
            },
        );
    }
    let index = g.index();
    assert_eq!(index.node_at([25., 540.], [20., 5.]), Some(99));
    assert_eq!(index.node_at([149., 540.], [0., 0.]), None);
    assert_eq!(index.node_at([f32::NAN, 0.], [0., 0.]), None);
}
