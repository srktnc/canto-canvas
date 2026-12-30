//! Application-owned workspace. Tab numbers index the application's stable title list.
use super::{Dock, Rect};
use serde::{Deserialize, Serialize};

#[derive(Clone, Copy, Debug)]
pub enum Placement {
    Before,
    After,
    Split(Dock, f32),
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
enum Node {
    Stack {
        tabs: Vec<usize>,
        active: usize,
    },
    Split {
        edge: Dock,
        fraction: f32,
        children: Box<[Node; 2]>,
    },
}
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
struct Floating {
    tab: usize,
    // Offset relative to the workspace, in logical pixels.
    bounds: [f32; 4],
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct DockLayout {
    root: Node,
    floating: Vec<Floating>,
}
impl Node {
    fn stack(&mut self, tab: usize) -> Option<&mut Node> {
        match self {
            Self::Stack { tabs, .. } => tabs.contains(&tab).then_some(self),
            Self::Split { children, .. } => children.iter_mut().find_map(|n| n.stack(tab)),
        }
    }
    fn valid(&self, ids: &mut Vec<usize>) -> bool {
        match self {
            Self::Stack { tabs, active } => {
                ids.extend(tabs);
                tabs.contains(active)
            }
            Self::Split {
                fraction, children, ..
            } => (0.1..=0.9).contains(fraction) && children.iter().all(|n| n.valid(ids)),
        }
    }
    // Return whether this subtree is now empty.
    fn remove(&mut self, tab: usize) -> bool {
        match self {
            Self::Stack { tabs, active } => {
                tabs.retain(|&i| i != tab);
                if tabs.is_empty() {
                    return true;
                }
                if *active == tab {
                    *active = tabs[0]
                }
            }
            Self::Split { children, .. } => {
                for i in 0..2 {
                    if children[i].remove(tab) {
                        *self = children[1 - i].clone();
                        break;
                    }
                }
            }
        }
        false
    }
}

impl DockLayout {
    /// Start with a single stack. A workspace always retains one docked tab.
    pub fn new(count: usize) -> Self {
        assert!(count > 0);
        Self {
            root: Node::Stack {
                tabs: (0..count).collect(),
                active: 0,
            },
            floating: vec![],
        }
    }
    pub fn to_json(&self) -> String {
        serde_json::to_string(self).unwrap()
    }
    /// Require every current tab exactly once, including floating windows.
    pub fn from_json(json: &str, count: usize) -> Result<Self, String> {
        let layout: Self = serde_json::from_str(json).map_err(|e| e.to_string())?;
        let mut ids = vec![];
        if !layout.root.valid(&mut ids) {
            return Err("Invalid dock split or active tab".into());
        }
        for f in &layout.floating {
            if !f.bounds.iter().all(|v| v.is_finite()) || f.bounds[2] <= 0. || f.bounds[3] <= 0. {
                return Err("Invalid floating bounds".into());
            }
            ids.push(f.tab);
        }
        ids.sort_unstable();
        if ids.into_iter().ne(0..count) {
            return Err("Workspace tab list changed".into());
        }
        Ok(layout)
    }
    fn detach(&mut self, tab: usize) -> bool {
        if let Some(i) = self.floating.iter().position(|f| f.tab == tab) {
            self.floating.remove(i);
        } else {
            if matches!(&self.root,Node::Stack{tabs,..} if tabs.len()==1)
                || self.root.stack(tab).is_none()
            {
                return false;
            }
            self.root.remove(tab);
        }
        true
    }
    /// Move a tab relative to a docked tab. Invalid moves leave the model unchanged.
    pub fn place(&mut self, tab: usize, target: usize, position: Placement) -> bool {
        if tab == target
            || matches!(position,Placement::Split(_,t) if !(0.1..=0.9).contains(&t))
            || self.root.stack(target).is_none()
            || !self.detach(tab)
        {
            return false;
        }
        self.insert(tab, target, position)
    }
    fn insert(&mut self, tab: usize, target: usize, position: Placement) -> bool {
        if matches!(position,Placement::Split(_,t) if !(0.1..=0.9).contains(&t)) {
            return false;
        }
        let Some(stack) = self.root.stack(target) else {
            return false;
        };
        if let Placement::Split(edge, fraction) = position {
            let new = Node::Stack {
                tabs: vec![tab],
                active: tab,
            };
            *stack = Node::Split {
                edge,
                fraction,
                children: Box::new([new, stack.clone()]),
            };
        } else if let Node::Stack { tabs, active } = stack {
            let index = tabs.iter().position(|&i| i == target).unwrap();
            tabs.insert(
                index + usize::from(matches!(position, Placement::After)),
                tab,
            );
            *active = tab;
        }
        true
    }
    /// Float a tab within the current window. Coordinates are relative to the workspace.
    pub fn float(&mut self, tab: usize, r: Rect) -> bool {
        let bounds = [r.x, r.y, r.w, r.h];
        if !bounds.iter().all(|v| v.is_finite()) || r.w <= 0. || r.h <= 0. || !self.detach(tab) {
            return false;
        }
        self.floating.push(Floating { tab, bounds });
        true
    }
}

/// One global tab namespace across host-owned native windows.
/// The host supplies window slots and maps them to native handles.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct DockWindows {
    layouts: std::collections::BTreeMap<usize, DockLayout>,
}
impl DockWindows {
    pub fn new(count: usize) -> Self {
        Self {
            layouts: std::collections::BTreeMap::from([(0, DockLayout::new(count))]),
        }
    }
    pub fn layout(&self, window: usize) -> Option<&DockLayout> {
        self.layouts.get(&window)
    }
    pub fn to_json(&self) -> String {
        serde_json::to_string(self).unwrap()
    }
    pub fn from_json(source: &str, count: usize) -> Result<Self, String> {
        let workspace: Self = serde_json::from_str(source).map_err(|e| e.to_string())?;
        let mut ids = Vec::new();
        if workspace.layouts.is_empty() {
            return Err("missing dock windows".into());
        }
        for layout in workspace.layouts.values() {
            if !layout.root.valid(&mut ids) {
                return Err("invalid dock structure".into());
            }
            for f in &layout.floating {
                if !f.bounds.iter().all(|v| v.is_finite()) || f.bounds[2] <= 0. || f.bounds[3] <= 0.
                {
                    return Err("invalid floating bounds".into());
                }
                ids.push(f.tab)
            }
        }
        ids.sort_unstable();
        if ids.into_iter().ne(0..count) {
            return Err("duplicate or missing tab".into());
        }
        Ok(workspace)
    }
    /// Recover a saved workspace after one or more native windows disappeared.
    /// Fold unavailable layouts into the first live slot without discarding tabs.
    /// Malformed saves are rejected, leaving the caller's current layout intact.
    pub fn restore_slots(source: &str, count: usize, live: &[usize]) -> Result<Self, String> {
        let &home = live.first().ok_or("no live dock windows")?;
        let mut result = Self::from_json(source, count)?;
        let missing: Vec<_> = result
            .layouts
            .keys()
            .copied()
            .filter(|id| !live.contains(id))
            .collect();
        for id in missing {
            if result.layouts.contains_key(&home) {
                if !result.merge(id, home, Dock::Right, 0.4) {
                    return Err("cannot recover dock slot".into());
                }
            } else {
                let layout = result.layouts.remove(&id).unwrap();
                result.layouts.insert(home, layout);
            }
        }
        Ok(result)
    }
    /// Move a tab to another window. Pass no destination anchor only when
    /// starting an empty window. The final tab removes its previous window slot.
    pub fn transfer(
        &mut self,
        source: usize,
        destination: usize,
        tab: usize,
        anchor: Option<(usize, Placement)>,
    ) -> bool {
        if source == destination {
            return anchor.is_some_and(|(target, place)| {
                self.layouts
                    .get_mut(&source)
                    .is_some_and(|l| l.place(tab, target, place))
            });
        }
        let Some(mut from) = self.layouts.get(&source).cloned() else {
            return false;
        };
        let last = matches!(&from.root,Node::Stack{tabs,..} if tabs.as_slice()==[tab])
            && from.floating.is_empty();
        if !last && !from.detach(tab) {
            return false;
        }
        let next = match (self.layouts.get(&destination), anchor) {
            (None, None) => DockLayout {
                root: Node::Stack {
                    tabs: vec![tab],
                    active: tab,
                },
                floating: vec![],
            },
            (Some(layout), Some((target, place))) => {
                let mut next = layout.clone();
                if !next.insert(tab, target, place) {
                    return false;
                }
                next
            }
            _ => return false,
        };
        if last {
            self.layouts.remove(&source);
        } else {
            self.layouts.insert(source, from);
        }
        self.layouts.insert(destination, next);
        true
    }
    /// Merge the complete source layout as a split, preserving all its stacks.
    pub fn merge(&mut self, source: usize, destination: usize, edge: Dock, fraction: f32) -> bool {
        if source == destination
            || !self.layouts.contains_key(&destination)
            || !(0.1..=0.9).contains(&fraction)
        {
            return false;
        }
        let Some(mut from) = self.layouts.remove(&source) else {
            return false;
        };
        let to = self.layouts.get_mut(&destination).unwrap();
        to.root = Node::Split {
            edge,
            fraction,
            children: Box::new([from.root, to.root.clone()]),
        };
        to.floating.append(&mut from.floating);
        true
    }
}

/// A borrowed branch of the workspace, without ownership of its tab IDs.
pub struct NodeRef<'a>(&'a mut Node);
/// A renderer may adjust the active tab and divider without rearranging the tree.
pub enum DockView<'a> {
    Stack {
        tabs: &'a [usize],
        active: &'a mut usize,
    },
    Split {
        edge: Dock,
        fraction: &'a mut f32,
        children: [NodeRef<'a>; 2],
    },
}
impl<'a> NodeRef<'a> {
    pub fn view(self) -> DockView<'a> {
        match self.0 {
            Node::Stack { tabs, active } => DockView::Stack { tabs, active },
            Node::Split {
                edge,
                fraction,
                children,
            } => {
                let [a, b] = children.as_mut();
                DockView::Split {
                    edge: *edge,
                    fraction,
                    children: [NodeRef(a), NodeRef(b)],
                }
            }
        }
    }
}
impl DockLayout {
    pub fn root_mut(&mut self) -> NodeRef<'_> {
        NodeRef(&mut self.root)
    }
    /// Floating tab IDs and their editable logical bounds.
    pub fn floating_mut(&mut self) -> impl Iterator<Item = (usize, &mut [f32; 4])> {
        self.floating.iter_mut().map(|f| (f.tab, &mut f.bounds))
    }
}
impl DockWindows {
    pub fn layout_mut(&mut self, slot: usize) -> Option<&mut DockLayout> {
        self.layouts.get_mut(&slot)
    }
}
#[test]
fn window_transfers_preserve_global_identity_and_rollback() {
    let mut w = DockWindows::new(4);
    assert!(w.transfer(0, 1, 2, None));
    let snapshot = w.to_json();
    assert!(!w.transfer(0, 1, 0, Some((3, Placement::After))));
    assert_eq!(w.to_json(), snapshot);
    assert!(w.transfer(0, 1, 0, Some((2, Placement::Split(Dock::Left, 0.4)))));
    assert_eq!(DockWindows::from_json(&w.to_json(), 4).unwrap(), w);
    assert!(w.transfer(1, 0, 2, Some((1, Placement::Before))));
    assert!(w.transfer(1, 0, 0, Some((1, Placement::After))));
    assert!(w.layout(1).is_none());
    assert!(w.transfer(0, 3, 1, None));
    assert!(w.merge(3, 0, Dock::Right, 0.25));
    assert_eq!(DockWindows::from_json(&w.to_json(), 4).unwrap(), w);
    assert!(DockWindows::from_json(&w.to_json(), 3).is_err());
}
#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn move_resize_restore_and_collapse() {
        let mut d = DockLayout::new(4);
        assert!(d.place(3, 0, Placement::Before));
        assert_eq!(
            d.root,
            Node::Stack {
                tabs: vec![3, 0, 1, 2],
                active: 3
            }
        );
        assert!(d.place(1, 0, Placement::Split(Dock::Left, 0.25)));
        assert!(d.place(2, 1, Placement::Split(Dock::Bottom, 0.7)));
        assert!(d.float(1, Rect::new(0., 0., 100., 300.)));
        assert_eq!(DockLayout::from_json(&d.to_json(), 4).unwrap(), d);
        for tab in [1, 2, 3] {
            assert!(d.place(tab, 0, Placement::After))
        }
        assert_eq!(
            d.root,
            Node::Stack {
                tabs: vec![0, 3, 2, 1],
                active: 3
            }
        );
    }
    #[test]
    fn rejects_broken_layouts_and_invalid_moves() {
        let mut d = DockLayout::new(2);
        let saved = d.to_json();
        assert!(!d.place(1, 0, Placement::Split(Dock::Top, f32::NAN)));
        assert!(!d.place(1, 42, Placement::After));
        assert_eq!(d.to_json(), saved);
        assert!(DockLayout::from_json(&saved, 3).is_err());
        assert!(DockLayout::from_json(&saved.replace("[0,1]", "[0,0]"), 2).is_err());
        assert!(DockLayout::from_json(&saved.replace("\"active\":0", "\"active\":3"), 2).is_err());
        assert!(d.float(1, Rect::new(1., 2., 3., 4.)));
        assert!(!d.float(0, Rect::new(1., 2., 3., 4.)));
    }
}

#[test]
fn recover_unavailable_native_slots() {
    let mut w = DockWindows::new(4);
    assert!(w.transfer(0, 1, 2, None));
    assert!(w.transfer(0, 2, 3, None));
    let saved = w.to_json();
    for slots in [&[3][..], &[1, 0][..]] {
        let restored = DockWindows::restore_slots(&saved, 4, slots).unwrap();
        assert!(restored.layouts.keys().all(|id| slots.contains(id)));
        assert!(DockWindows::from_json(&restored.to_json(), 4).is_ok());
    }
    assert!(DockWindows::restore_slots(&saved, 4, &[]).is_err());
    assert!(DockWindows::restore_slots(&saved, 3, &[1]).is_err());
}

impl DockLayout {
    /// Preview a drop without mutating the current workspace. Discard on
    /// Escape, or replace the live layout with the result on release.
    pub fn preview_drop(
        &self,
        tab: usize,
        target: usize,
        placement: Placement,
        allow: impl FnOnce(usize, usize, Placement) -> bool,
    ) -> Option<Self> {
        if !allow(tab, target, placement) {
            return None;
        }
        let mut next = self.clone();
        next.place(tab, target, placement).then_some(next)
    }
}
#[test]
fn cancelled_dock_preview_keeps_the_workspace() {
    let layout = DockLayout::new(3);
    let p = Placement::Split(Dock::Right, 0.5);
    assert!(layout.preview_drop(0, 1, p, |_, _, _| false).is_none());
    assert_ne!(
        layout.preview_drop(0, 1, p, |_, _, _| true).unwrap(),
        layout
    );
    assert_eq!(layout, DockLayout::new(3));
}

impl DockLayout {
    /// Resize or move a floating tab, keeping its entire rectangle inside
    /// the workspace. Invalid dimensions leave the current layout intact.
    pub fn constrain_float(
        &mut self,
        tab: usize,
        desired: Rect,
        workspace: Rect,
        min: [f32; 2],
    ) -> bool {
        if [
            desired.x,
            desired.y,
            desired.w,
            desired.h,
            workspace.x,
            workspace.y,
            workspace.w,
            workspace.h,
            min[0],
            min[1],
        ]
        .iter()
        .any(|f| !f.is_finite())
            || min[0] <= 0.
            || min[1] <= 0.
            || min[0] > workspace.w
            || min[1] > workspace.h
            || desired.w <= 0.
            || desired.h <= 0.
        {
            return false;
        }
        let w = desired.w.clamp(min[0], workspace.w);
        let h = desired.h.clamp(min[1], workspace.h);
        let x = workspace.x + (desired.x - workspace.x).clamp(0., workspace.w - w);
        let y = workspace.y + (desired.y - workspace.y).clamp(0., workspace.h - h);
        let Some(item) = self.floating.iter_mut().find(|f| f.tab == tab) else {
            return false;
        };
        if !x.is_finite() || !y.is_finite() || item.bounds == [x, y, w, h] {
            return false;
        }
        item.bounds = [x, y, w, h];
        true
    }
}
#[test]
fn constrain_panel_after_resize() {
    let mut d = DockLayout::new(3);
    let r = Rect::new(0., 0., 500., 400.);
    assert!(d.float(2, r));
    assert!(d.constrain_float(2, Rect::new(700., -2., 15., 620.), r, [100., 90.]));
    assert_eq!(d.floating[0].bounds, [400., 0., 100., 400.]);
    assert!(!d.constrain_float(2, r, r, [999., 90.]));
}

impl DockWindows {
    /// Move a group into one tab stack, preserving the caller's order.
    /// Passing no anchor starts an empty destination window.
    pub fn transfer_group(
        &mut self,
        source: usize,
        destination: usize,
        tabs: &[usize],
        anchor: Option<(usize, Placement)>,
    ) -> bool {
        if tabs.is_empty() || source == destination {
            return false;
        }
        let mut next = self.clone();
        let mut at = anchor;
        for &id in tabs {
            if !next.transfer(source, destination, id, at) {
                return false;
            }
            at = Some((id, Placement::After));
        }
        *self = next;
        true
    }
}
#[test]
fn group_transfer_is_all_or_nothing() {
    let mut d = DockWindows::new(8);
    let before = d.clone();
    assert!(!d.transfer_group(0, 2, &[1, 2, 1], None));
    assert_eq!(d, before);
    assert!(d.transfer_group(0, 2, &[5, 2, 0], None));
    assert!(matches!(&d.layout(2).unwrap().root,Node::Stack{tabs,..} if tabs==&[5,2,0]));
    assert_eq!(DockWindows::from_json(&d.to_json(), 8).unwrap(), d);
}

impl DockWindows {
    /// Serialize with the application's stable panel keys in tab-index order.
    pub fn save_named(&self, keys: &[String]) -> Result<String, String> {
        Self::from_json(&self.to_json(), keys.len())?;
        let distinct: std::collections::BTreeSet<_> = keys.iter().collect();
        if distinct.len() != keys.len() || keys.iter().any(|s| s.trim().is_empty()) {
            return Err("empty or duplicate panel ID".into());
        }
        serde_json::to_string(&(1u32, keys, self)).map_err(|e| e.to_string())
    }
    /// Restore a saved layout when the same panel IDs have different indices.
    pub fn load_named(json: &str, keys: &[String]) -> Result<Self, String> {
        let (version, stored, mut dock): (u32, Vec<String>, Self) =
            serde_json::from_str(json).map_err(|e| e.to_string())?;
        if version != 1 || stored.len() != keys.len() {
            return Err("workspace version or panel count changed".into());
        }
        dock.save_named(&stored)?;
        let index: std::collections::BTreeMap<_, _> =
            keys.iter().enumerate().map(|(i, k)| (k, i)).collect();
        let order = stored
            .iter()
            .map(|key| {
                index
                    .get(key)
                    .copied()
                    .ok_or_else(|| format!("missing panel {key}"))
            })
            .collect::<Result<Vec<_>, _>>()?;
        fn remap(n: &mut Node, order: &[usize]) {
            match n {
                Node::Stack { tabs, active } => {
                    *active = order[*active];
                    for i in tabs {
                        *i = order[*i];
                    }
                }
                Node::Split { children, .. } => {
                    for child in children.iter_mut() {
                        remap(child, order);
                    }
                }
            }
        }
        for layout in dock.layouts.values_mut() {
            remap(&mut layout.root, &order);
            for f in &mut layout.floating {
                f.tab = order[f.tab];
            }
        }
        Ok(dock)
    }
}
#[test]
fn workspace_keys_survive_reordering() {
    let mut w = DockWindows::new(3);
    assert!(w.transfer(0, 1, 2, None));
    let mut keys = ["files".into(), "edit".into(), "settings".into()];
    let save = w.save_named(&keys).unwrap();
    keys.swap(2, 0);
    let restored = DockWindows::load_named(&save, &keys).unwrap();
    assert!(matches!(
        restored.layout(1).unwrap().root,
        Node::Stack { active: 0, .. }
    ));
    keys[0] = keys[1].clone();
    assert!(DockWindows::load_named(&save, &keys).is_err());
}
