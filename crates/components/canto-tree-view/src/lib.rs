//! Virtual tree model and rendering hooks.
use canto_core::{Rect, virtual_list::VirtualList};
use std::collections::{HashMap, HashSet};
pub trait TreeView {
    fn tree_row(
        &mut self,
        id: u64,
        rect: Rect,
        depth: usize,
        label: &str,
        branch: Option<&mut bool>,
        selected: bool,
    ) -> bool;
    /// Return the dragged node ID and whether the drag ended above this row.
    fn drop_target(&self, rect: Rect) -> Option<(u64, bool)>;
    fn indicate_drop(&mut self, rect: Rect);
    fn extend_selection(&self) -> bool;
}
/// A branch requests its children on first expansion. IDs double as panel
/// control IDs and must be unique across the panel.
pub struct Item {
    pub id: u64,
    pub label: String,
    pub branch: bool,
}
struct Node {
    label: String,
    parent: Option<u64>,
    children: Option<Vec<u64>>,
    expanded: bool,
    pending: bool,
    line: Option<usize>,
}
pub struct Tree {
    nodes: HashMap<u64, Node>,
    roots: Vec<u64>,
    visible: Vec<(u64, usize)>,
    viewport: VirtualList,
    pub selected: Option<u64>,
    range_anchor: Option<u64>,
}
impl Tree {
    pub fn new(roots: Vec<Item>, height: f32) -> Result<Self, String> {
        if !height.is_finite() || height <= 0. {
            return Err("invalid row height".into());
        }
        let mut tree = Self {
            nodes: HashMap::new(),
            roots: vec![],
            visible: vec![],
            viewport: VirtualList::new(0, height),
            range_anchor: None,
            selected: None,
        };
        tree.roots = tree.insert(None, roots)?;
        tree.rebuild();
        Ok(tree)
    }
    fn insert(&mut self, parent: Option<u64>, items: Vec<Item>) -> Result<Vec<u64>, String> {
        let mut ids = HashSet::new();
        if items
            .iter()
            .any(|item| self.nodes.contains_key(&item.id) || !ids.insert(item.id))
        {
            return Err("duplicate tree ID".into());
        }
        Ok(items
            .into_iter()
            .map(|item| {
                self.nodes.insert(
                    item.id,
                    Node {
                        label: item.label,
                        parent,
                        children: (!item.branch).then(Vec::new),
                        expanded: false,
                        pending: false,
                        line: None,
                    },
                );
                item.id
            })
            .collect())
    }
    fn rebuild(&mut self) {
        for (id, _) in self.visible.drain(..) {
            self.nodes.get_mut(&id).unwrap().line = None;
        }
        let mut stack: Vec<_> = self.roots.iter().rev().map(|&id| (id, 0)).collect();
        while let Some((id, depth)) = stack.pop() {
            self.nodes.get_mut(&id).unwrap().line = Some(self.visible.len());
            self.visible.push((id, depth));
            let node = &self.nodes[&id];
            if node.expanded
                && let Some(children) = &node.children
            {
                stack.extend(children.iter().rev().map(|&id| (id, depth + 1)));
            }
        }
        self.viewport.resize(self.visible.len());
    }
    fn refresh_branch(&mut self, id: u64) {
        let Some(line) = self.nodes[&id].line else {
            return;
        };
        let depth = self.visible[line].1;
        let start = line + 1;
        let end = start
            + self.visible[start..]
                .iter()
                .take_while(|(_, d)| *d > depth)
                .count();
        for &(child, _) in &self.visible[start..end] {
            self.nodes.get_mut(&child).unwrap().line = None;
            if self.range_anchor == Some(child) {
                self.range_anchor = Some(id)
            }
            if self.selected == Some(child) {
                self.selected = Some(id)
            }
        }
        let mut added = Vec::new();
        let mut stack = vec![(id, depth)];
        while let Some((current, d)) = stack.pop() {
            if current != id {
                added.push((current, d))
            }
            let node = &self.nodes[&current];
            if node.expanded
                && let Some(children) = &node.children
            {
                stack.extend(children.iter().rev().map(|child| (*child, d + 1)));
            }
        }
        if start == end && added.is_empty() {
            return;
        }
        self.visible.splice(start..end, added);
        for (i, &(key, _)) in self.visible.iter().enumerate().skip(start) {
            self.nodes.get_mut(&key).unwrap().line = Some(i);
        }
        self.viewport.resize(self.visible.len());
    }
    fn selection_lines(&self) -> std::ops::Range<usize> {
        let Some(focus) = self.selected.and_then(|id| self.nodes.get(&id)?.line) else {
            return 0..0;
        };
        let anchor = self
            .range_anchor
            .and_then(|id| self.nodes.get(&id)?.line)
            .unwrap_or(focus);
        anchor.min(focus)..anchor.max(focus) + 1
    }
    /// Contiguous visible selection in display order. Endpoints use stable IDs.
    pub fn selection(&self) -> &[(u64, usize)] {
        &self.visible[self.selection_lines()]
    }
    /// Hold Shift to extend the selection without expanding a branch.
    pub fn select(&mut self, id: u64, extend: bool) -> bool {
        let Some(line) = self.nodes.get(&id).and_then(|n| n.line) else {
            return false;
        };
        self.range_anchor = if extend {
            self.range_anchor.or(self.selected)
        } else {
            None
        };
        self.selected = Some(id);
        self.viewport.reveal(line);
        true
    }
    /// Route a navigation key to the focused tree. Returns the ID to load,
    /// just like draw. Only visible rows participate.
    pub fn navigate(&mut self, key: winit::keyboard::NamedKey) -> Option<u64> {
        self.navigate_range(key, false)
    }
    pub fn navigate_range(&mut self, key: winit::keyboard::NamedKey, extend: bool) -> Option<u64> {
        use winit::keyboard::NamedKey::*;
        let last = self.visible.len().checked_sub(1)?;
        let active = self.selected.and_then(|id| self.nodes.get(&id)?.line);
        let line = active.unwrap_or(0);
        let page = self.viewport.visible(0).len().saturating_sub(1).max(1);
        let id = self.visible[line].0;
        let node = &self.nodes[&id];
        let target = match key {
            Home => 0,
            End => last,
            ArrowUp => line.saturating_sub(1),
            ArrowDown => active.map_or(0, |i| (i + 1).min(last)),
            PageUp => line.saturating_sub(page),
            PageDown => (line + page).min(last),
            ArrowLeft if !node.expanded => node
                .parent
                .and_then(|id| self.nodes[&id].line)
                .unwrap_or(line),
            ArrowRight if node.expanded => node
                .children
                .as_ref()
                .and_then(|children| children.first())
                .and_then(|id| self.nodes[id].line)
                .unwrap_or(line),
            ArrowLeft | ArrowRight | Enter | Space => {
                self.selected = Some(id);
                self.viewport.reveal(line);
                return self.toggle(id).then_some(id);
            }
            _ => return None,
        };
        self.select(self.visible[target].0, extend);
        None
    }
    pub fn visible(&self) -> &[(u64, usize)] {
        &self.visible
    }
    pub fn scroll(&mut self, pixels: f32) -> bool {
        self.viewport.scroll(pixels)
    }
    /// Returns true only when the host should begin loading this branch.
    pub fn toggle(&mut self, id: u64) -> bool {
        let Some(node) = self.nodes.get_mut(&id) else {
            return false;
        };
        if node.children.as_ref().is_some_and(Vec::is_empty) {
            return false;
        }
        node.expanded = !node.expanded;
        let request = node.expanded && node.children.is_none() && !node.pending;
        node.pending |= request;
        self.refresh_branch(id);
        request
    }
    /// Supply a complete child list or None to allow a retry after failure.
    pub fn resolve(&mut self, id: u64, children: Option<Vec<Item>>) -> Result<(), String> {
        if !self.nodes.get(&id).is_some_and(|node| node.pending) {
            return Err("no pending child request".into());
        }
        let children = children
            .map(|items| self.insert(Some(id), items))
            .transpose()?;
        let node = self.nodes.get_mut(&id).unwrap();
        node.pending = false;
        node.expanded &= children.is_some();
        node.children = children;
        self.refresh_branch(id);
        Ok(())
    }
    /// Commit successful lazy requests atomically with one visible-index rebuild.
    /// Invalid batches leave all requests pending. Prefer resolve for single loads.
    pub fn resolve_batch(&mut self, batch: Vec<(u64, Vec<Item>)>) -> Result<(), String> {
        if batch.is_empty() {
            return Ok(());
        }
        let mut requests = HashSet::new();
        let mut seen = HashSet::new();
        for (id, items) in &batch {
            if !self.nodes.get(id).is_some_and(|n| n.pending) || !requests.insert(*id) {
                return Err("missing or repeated pending child request".into());
            }
            if items
                .iter()
                .any(|item| self.nodes.contains_key(&item.id) || !seen.insert(item.id))
            {
                return Err("duplicate tree ID".into());
            }
        }
        for (id, items) in batch {
            let children = self.insert(Some(id), items)?;
            let node = self.nodes.get_mut(&id).unwrap();
            node.pending = false;
            node.children = Some(children);
        }
        self.rebuild();
        Ok(())
    }
    fn siblings(&mut self, parent: Option<u64>) -> &mut Vec<u64> {
        match parent {
            None => &mut self.roots,
            Some(id) => self.nodes.get_mut(&id).unwrap().children.as_mut().unwrap(),
        }
    }
    /// Move an entire subtree immediately before the target. Reject cycles.
    pub fn move_before(&mut self, id: u64, target: u64) -> bool {
        let (Some(source), Some(dest)) = (self.nodes.get(&id), self.nodes.get(&target)) else {
            return false;
        };
        let (from, to) = (source.parent, dest.parent);
        let mut ancestor = Some(target);
        while let Some(at) = ancestor {
            if at == id {
                return false;
            }
            ancestor = self.nodes[&at].parent;
        }
        self.siblings(from).retain(|&key| key != id);
        let list = self.siblings(to);
        let index = list.iter().position(|&key| key == target).unwrap();
        list.insert(index, id);
        self.nodes.get_mut(&id).unwrap().parent = to;
        self.rebuild();
        true
    }
    /// Move the visible selection as a group. Selected descendants travel
    /// with their parent and all parent checks run before the first mutation.
    pub fn move_selection_before(&mut self, target: u64) -> bool {
        let Some(destination) = self.nodes.get(&target) else {
            return false;
        };
        let to = destination.parent;
        let selected = self.selection();
        if selected.is_empty() {
            return false;
        }
        let keys: HashSet<_> = selected.iter().map(|&(id, _)| id).collect();
        let mut ancestor = Some(target);
        while let Some(id) = ancestor {
            if keys.contains(&id) {
                return false;
            }
            ancestor = self.nodes[&id].parent;
        }
        let mut parents = HashSet::new();
        let mut roots = Vec::new();
        for &(id, _) in selected {
            let parent = self.nodes[&id].parent;
            if parent.is_none_or(|p| !keys.contains(&p)) {
                roots.push(id);
                parents.insert(parent);
            }
        }
        for parent in parents {
            self.siblings(parent).retain(|id| !keys.contains(id));
        }
        for id in &roots {
            self.nodes.get_mut(id).unwrap().parent = to;
        }
        let list = self.siblings(to);
        let index = list.iter().position(|&key| key == target).unwrap();
        list.splice(index..index, roots);
        self.rebuild();
        true
    }
    /// Draw visible rows, handle click and drag release, and return the ID
    /// of a branch requiring its first load.
    pub fn render(&mut self, panel: &mut impl TreeView, area: Rect) -> Option<u64> {
        self.viewport.set_viewport(area.h);
        let selected = self.selection_lines();
        let mut clicked = None;
        let mut dropped = None;
        for line in self.viewport.visible(0) {
            let (id, depth) = self.visible[line];
            let node = &self.nodes[&id];
            let y = area.y + self.viewport.position(line);
            let top = y.max(area.y);
            let bottom = (y + self.viewport.size(line)).min(area.y + area.h);
            let rect = Rect::new(area.x, top, area.w, bottom - top);
            let mut open = node.expanded;
            let branch = !node.children.as_ref().is_some_and(Vec::is_empty);
            if panel.tree_row(
                id,
                rect,
                depth,
                &node.label,
                branch.then_some(&mut open),
                selected.contains(&line),
            ) {
                clicked = Some(id);
            }
            if let Some((source, released)) = panel.drop_target(rect)
                && source != id
                && self.nodes.contains_key(&source)
            {
                panel.indicate_drop(rect);
                if released {
                    dropped = Some((source, id));
                }
            }
        }
        if let Some((source, target)) = dropped {
            if self.selection().len() > 1 && self.selection().iter().any(|&(id, _)| id == source) {
                self.move_selection_before(target);
            } else {
                self.move_before(source, target);
            }
        }
        if let Some(id) = clicked {
            self.select(id, panel.extend_selection());
            if !panel.extend_selection() {
                return self.toggle(id).then_some(id);
            }
        }
        None
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    fn item(id: u64, branch: bool) -> Item {
        Item {
            id,
            label: format!("Node {id}"),
            branch,
        }
    }

    #[test]
    fn move_selected_roots_preserves_children_and_rejects_cycles() {
        let mut tree = Tree::new(vec![item(0, false), item(1, true), item(2, false)], 20.).unwrap();
        assert!(tree.toggle(1));
        tree.resolve(1, Some(vec![item(3, true)])).unwrap();
        assert!(tree.toggle(3));
        tree.resolve(3, Some(vec![item(4, false)])).unwrap();
        tree.select(1, false);
        tree.select(3, true);
        let before = tree.visible().to_vec();
        assert!(!tree.move_selection_before(4));
        assert_eq!(tree.visible(), before);
        tree.select(2, true);
        assert!(tree.move_selection_before(0));
        assert_eq!(tree.visible(), &[(1, 0), (3, 1), (4, 2), (2, 0), (0, 0)]);
        tree.toggle(1);
        assert_eq!(tree.visible(), &[(1, 0), (2, 0), (0, 0)]);
    }
    #[test]
    fn lazy_batches_and_extended_selection_are_atomic() {
        let mut tree = Tree::new(vec![item(0, true), item(1, true)], 20.).unwrap();
        assert!(tree.toggle(0) && tree.toggle(1));
        assert!(
            tree.resolve_batch(vec![(0, vec![item(2, false)]), (1, vec![item(2, false)])])
                .is_err()
        );
        assert_eq!(tree.visible().len(), 2);
        tree.resolve_batch(vec![(0, vec![item(2, false)]), (1, vec![item(3, false)])])
            .unwrap();
        tree.select(2, false);
        tree.navigate_range(winit::keyboard::NamedKey::End, true);
        assert_eq!(tree.selection(), &[(2, 1), (1, 0), (3, 1)]);
        tree.toggle(0);
        assert_eq!(tree.selection(), &[(0, 0), (1, 0), (3, 1)]);
        tree.navigate(winit::keyboard::NamedKey::Home);
        assert_eq!(tree.selection(), &[(0, 0)]);
    }
    #[test]
    fn keyboard_tracks_loaded_descendants_and_collapsed_selection() {
        use winit::keyboard::NamedKey::*;
        let mut t = Tree::new(vec![item(1, true), item(2, false)], 24.).unwrap();
        t.viewport.set_viewport(48.);
        t.navigate(ArrowDown);
        assert_eq!(t.navigate(ArrowRight), Some(1));
        t.resolve(1, Some(vec![item(3, true), item(4, false)]))
            .unwrap();
        t.navigate(ArrowRight);
        assert_eq!(t.navigate(ArrowRight), Some(3));
        t.resolve(3, Some(vec![item(5, false)])).unwrap();
        t.navigate(ArrowRight);
        assert_eq!(t.selected, Some(5));
        t.toggle(1);
        assert_eq!(t.selected, Some(1));
        t.navigate(End);
        assert_eq!(t.selected, Some(2));
        t.toggle(1);
        t.navigate(ArrowUp);
        assert_eq!(t.selected, Some(4));
        let order = t.visible.clone();
        t.rebuild();
        assert_eq!(order, t.visible);
        for (line, (id, _)) in order.iter().enumerate() {
            assert_eq!(t.nodes[id].line, Some(line))
        }
    }
    #[test]
    fn lazy_children_resolve_when_collapsed_and_move_as_subtrees() {
        let mut tree = Tree::new(vec![item(10, true), item(20, false)], 24.).unwrap();
        assert!(tree.toggle(10));
        assert!(!tree.toggle(10));
        assert!(tree.resolve(10, Some(vec![item(20, false)])).is_err());
        tree.resolve(10, Some(vec![item(11, true), item(12, false)]))
            .unwrap();
        assert_eq!(tree.visible(), [(10, 0), (20, 0)]);
        assert!(!tree.toggle(10));
        assert!(tree.toggle(11));
        tree.resolve(11, None).unwrap();
        assert!(tree.toggle(11));
        tree.resolve(11, Some(vec![item(13, false)])).unwrap();
        assert!(!tree.move_before(10, 13));
        tree.selected = Some(13);
        assert!(tree.move_before(11, 20));
        assert_eq!(
            tree.visible(),
            [(10, 0), (12, 1), (11, 0), (13, 1), (20, 0)]
        );
        assert_eq!(tree.selected, Some(13));
        assert!(tree.move_before(20, 10));
        assert_eq!(tree.visible()[0], (20, 0));
    }
}

impl Tree {
    /// Expand loaded ancestors and reveal a known item by its stable ID.
    pub fn reveal_path(&mut self, id: u64) -> bool {
        let Some(node) = self.nodes.get(&id) else {
            return false;
        };
        let mut parent = node.parent;
        let mut changed = false;
        while let Some(key) = parent {
            let n = self.nodes.get_mut(&key).unwrap();
            changed |= !n.expanded;
            n.expanded = true;
            parent = n.parent;
        }
        if changed {
            self.rebuild();
        }
        self.select(id, false)
    }
}
#[test]
fn reveal_opens_hidden_parent() {
    let mut tree = Tree::new(
        vec![Item {
            id: 1,
            label: "root".into(),
            branch: true,
        }],
        20.,
    )
    .unwrap();
    assert!(tree.toggle(1));
    tree.resolve(
        1,
        Some(vec![Item {
            id: 2,
            label: "file".into(),
            branch: false,
        }]),
    )
    .unwrap();
    tree.toggle(1);
    assert_eq!(tree.visible().len(), 1);
    assert!(tree.reveal_path(2));
    assert_eq!(tree.selection(), &[(2, 1)]);
}
