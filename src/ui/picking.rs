//! Ordered bounds for wide sets of leaf siblings. Nodes cover consecutive
//! paint-order ranges, so the last matching child still wins on overlap.
use super::{Element, Ui};
use std::{cell::RefCell, collections::HashMap};

const BLOCK: usize = 8;
const MIN_CHILDREN: usize = 64;

#[derive(Default)]
pub(super) struct Picking(RefCell<HashMap<usize, Option<Tree>>>);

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

struct Tree {
    reference: usize,
    bounds: Vec<Bounds>,
}
impl Tree {
    fn build(ui: &Ui, parent: usize) -> Option<Self> {
        let el = &ui.elements[parent];
        let children = &el.children;
        // A descendant might overflow its parent. Only leaf bounds are final.
        if el.subtree_end != parent + 1 + children.len() || el.style.preserve_depth {
            return None;
        }
        let start = ui.active.partition_point(|&j| j <= parent);
        let end = ui.active.partition_point(|&j| j < el.subtree_end);
        let active = &ui.active[start..end];
        if active.len() > children.len() / BLOCK {
            return None;
        }
        let base = children.len().div_ceil(BLOCK).next_power_of_two();
        let mut bounds = vec![Bounds::EMPTY; 2 * base];
        let mut reference: Option<usize> = None;
        let mut indexed = 0;
        for (k, &j) in children.iter().enumerate() {
            let child = &ui.elements[j];
            let node = &mut bounds[base + k / BLOCK];
            // Keep exceptional leaves in the exact traversal. All indexed
            // leaves share one local matrix and follow parent scrolling.
            if active.binary_search(&j).is_ok()
                || matches!(
                    child.style.layout.position,
                    taffy::Position::Fixed | taffy::Position::Sticky
                )
                || reference.is_some_and(|r| ui.elements[r].local_matrix != child.local_matrix)
            {
                *node = Bounds::ALL;
                continue;
            }
            reference.get_or_insert(j);
            let r = child.bounds;
            *node = node.union(Bounds {
                left: r.x,
                top: r.y,
                right: r.x + r.w,
                bottom: r.y + r.h,
            });
            indexed += 1;
        }
        if indexed < children.len() / 2 {
            return None;
        }
        for k in (1..base).rev() {
            bounds[k] = bounds[2 * k].union(bounds[2 * k + 1]);
        }
        Some(Self {
            reference: reference?,
            bounds,
        })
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

impl Picking {
    pub(super) fn reset(&mut self) {
        self.0.get_mut().clear();
    }
    pub(super) fn invalidate(&mut self, parent: Option<usize>) {
        if let Some(i) = parent {
            self.0.get_mut().remove(&i);
        }
    }
}

impl Ui {
    pub(super) fn hit_children(
        &self,
        i: usize,
        x: f32,
        y: f32,
        accept: fn(&Element) -> bool,
    ) -> Option<usize> {
        let children = &self.elements[i].children;
        let hit = |j| self.hit(j, x, y, accept);
        if children.len() >= MIN_CHILDREN && self.size.is_some() {
            // Drop the cache borrow before recursing through a non-leaf set.
            let mut trees = self.picking.0.borrow_mut();
            if let Some(tree) = trees.entry(i).or_insert_with(|| Tree::build(self, i))
                && let Some((a, b)) =
                    self.elements[tree.reference].local(self.world(tree.reference), x, y)
                && a.is_finite()
                && b.is_finite()
            {
                return tree.find(1, a, b, children, &hit);
            }
        }
        children.iter().rev().copied().find_map(hit)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::ui::{Action, Pointer};

    fn compare(ui: &Ui, parent: usize) {
        // Force the original reverse descent for the same coordinates,
        // then restore the actual index for the next mutation.
        let points = (0..1500)
            .map(|i| {
                (
                    ((i * 1723) % 571) as f32 * 0.5 - 20.,
                    ((i * 101) % 281) as f32 * 0.5 - 10.,
                )
            })
            .collect::<Vec<_>>();
        let indexed = points
            .iter()
            .map(|&(x, y)| ui.inspect_at(x, y))
            .collect::<Vec<_>>();
        let tree = ui
            .picking
            .0
            .borrow_mut()
            .insert(parent, None)
            .unwrap()
            .unwrap();
        for (&(x, y), actual) in points.iter().zip(indexed) {
            assert_eq!(actual, ui.inspect_at(x, y), "at {x}, {y}");
        }
        ui.picking.0.borrow_mut().insert(parent, Some(tree));
    }

    #[test]
    fn order_clipping_animation_and_direct_mutation_match_reverse_traversal() {
        let xml = format!(
            "<Grid><Button id='hot'/>{}<Box id='last'/></Grid>",
            "<Box/>".repeat(103)
        );
        let css="Grid{display:grid;grid-template-columns:repeat(12,20px);grid-auto-rows:12px;overflow:hidden}
            Button{z-index:3;animation:move 1s linear forwards}
            @keyframes move{from{transform:translateX(0)}to{transform:translateX(80px)}}
            Box:nth-child(10){transform:translateX(-24px)}
            Box:nth-child(11){pointer-events:none}
            Box:nth-child(12){visibility:hidden}
            .above{z-index:4;transform:translateY(-20px)}";
        let mut ui = Ui::parse(&xml, css).unwrap();
        ui.try_layout(236., 110.).unwrap();
        for t in [0., 0.25, 0.75, 1.] {
            ui.update(t);
            compare(&ui, 0);
            let x = t as f32 * 80. + 1.;
            assert_eq!(ui.inspect_at(x, 1.), Some(1));
            ui.pointer(x, 1., Pointer::Down);
            assert_eq!(
                ui.pointer(x, 1., Pointer::Up),
                Some(Action::Click("hot".into()))
            );
        }
        ui.get_mut("last").unwrap().bounds = crate::paint::Rect::new(35., 42., 5., 5.);
        assert_eq!(ui.inspect_at(36., 44.), Some(105));
        compare(&ui, 0);
        assert!(ui.set_class("last", "above"));
        ui.try_layout(190., 92.).unwrap();
        compare(&ui, 0);
    }

    #[test]
    fn scroll_sticky_and_relayout_use_current_coordinates() {
        let xml = format!(
            "<Window><List><Text id='top'>Title</Text>{}</List></Window>",
            "<Box/>".repeat(95)
        );
        let css = "List{height:80px;overflow:auto} Text,Box{height:10px;flex-shrink:0}
            Text{position:sticky;top:0;z-index:2}";
        let mut ui = Ui::parse(&xml, css).unwrap();
        ui.try_layout(220., 120.).unwrap();
        compare(&ui, 1);
        for dy in [75., 320., -65.] {
            assert!(ui.scroll(20., 40., 0., dy));
            assert_eq!(ui.inspect_at(10., 3.), Some(2));
            compare(&ui, 1);
        }
        ui.try_layout(125., 120.).unwrap();
        compare(&ui, 1);
    }

    #[test]
    fn nested_children_and_dense_animation_take_the_linear_path() {
        for (child, css) in [
            ("<Box><Leaf/></Box>", "Leaf{height:4px}"),
            (
                "<Box/>",
                "Box{animation:slide 1s infinite}@keyframes slide{to{transform:translateX(10px)}}",
            ),
        ] {
            let mut ui = Ui::parse(&format!("<Row>{}</Row>", child.repeat(80)), css).unwrap();
            ui.try_layout(120., 100.).unwrap();
            ui.inspect_at(0., 0.);
            assert!(matches!(ui.picking.0.borrow().get(&0), Some(None)));
        }
    }
}
