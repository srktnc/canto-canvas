//! Spatial index for picking children in reverse paint order.
//! Rebuild after the child order or indexed bounds change.
use canto_math::Rect;
const BLOCK: usize = 8;
#[derive(Clone, Copy)]
struct Bounds {
    left: f32,
    top: f32,
    right: f32,
    bottom: f32,
}
impl Bounds {
    const ALL: Self = Self {
        left: f32::NEG_INFINITY,
        top: f32::NEG_INFINITY,
        right: f32::INFINITY,
        bottom: f32::INFINITY,
    };
    const EMPTY: Self = Self {
        left: f32::INFINITY,
        top: f32::INFINITY,
        right: f32::NEG_INFINITY,
        bottom: f32::NEG_INFINITY,
    };
    fn union(self, b: Self) -> Self {
        Self {
            left: self.left.min(b.left),
            top: self.top.min(b.top),
            right: self.right.max(b.right),
            bottom: self.bottom.max(b.bottom),
        }
    }
}

pub struct Tree {
    bounds: Vec<Bounds>,
    count: usize,
}
impl Tree {
    /// Resolve one local rectangle per child. Return None for exceptional
    /// children that require exact testing at all coordinates.
    pub fn build(children: &[usize], mut rect: impl FnMut(usize) -> Option<Rect>) -> Option<Self> {
        let count = children.len();
        if count == 0 {
            return None;
        }
        let base = count.div_ceil(BLOCK).next_power_of_two();
        let mut bounds = vec![Bounds::EMPTY; 2 * base];
        let mut indexed = 0;
        for (k, &child) in children.iter().enumerate() {
            let node = &mut bounds[base + k / BLOCK];
            let Some(r) = rect(child) else {
                *node = Bounds::ALL;
                continue;
            };
            *node = node.union(Bounds {
                left: r.x,
                top: r.y,
                right: r.x + r.w,
                bottom: r.y + r.h,
            });
            indexed += 1;
        }
        if indexed == 0 || indexed < count / 2 {
            return None;
        }
        for k in (1..base).rev() {
            bounds[k] = bounds[2 * k].union(bounds[2 * k + 1]);
        }
        Some(Self { bounds, count })
    }
    /// Query the same child order used at construction. The callback performs
    /// final hit testing, including transforms and per-child clipping.
    pub fn hit(
        &self,
        x: f32,
        y: f32,
        children: &[usize],
        hit: impl Fn(usize) -> Option<usize>,
    ) -> Option<usize> {
        if children.len() != self.count {
            return children.iter().rev().copied().find_map(hit);
        }
        self.find(1, x, y, children, &hit)
    }
    fn find(
        &self,
        k: usize,
        x: f32,
        y: f32,
        children: &[usize],
        hit: &impl Fn(usize) -> Option<usize>,
    ) -> Option<usize> {
        let b = self.bounds[k];
        if x < b.left || y < b.top || x >= b.right || y >= b.bottom {
            return None;
        }
        let base = self.bounds.len() / 2;
        if k < base {
            return self
                .find(k * 2 + 1, x, y, children, hit)
                .or_else(|| self.find(k * 2, x, y, children, hit));
        }
        let start = (k - base) * BLOCK;
        children
            .get(start..)?
            .iter()
            .take(BLOCK)
            .rev()
            .copied()
            .find_map(hit)
    }
}

#[test]
fn overlap_and_exception_order() {
    let ids: Vec<_> = (0..19).collect();
    let tree = Tree::build(&ids, |j| (j != 7).then_some(Rect::new(0., 0., 10., 10.))).unwrap();
    assert_eq!(tree.hit(4., 4., &ids, Some), Some(18));
    assert_eq!(tree.hit(10., 4., &ids, |j| (j == 7).then_some(j)), Some(7));
    assert_eq!(tree.hit(4., 4., &ids, |j| (j < 13).then_some(j)), Some(12));
}
