//! Application-owned workspace. Tab numbers index the application's stable title list.
use super::*;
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

struct Area<'a> {
    id: u64,
    labels: &'a [&'a str],
    divider: usize,
    drop: Option<(usize, Placement, Rect)>,
    over_header: bool,
}
impl Area<'_> {
    fn draw(
        &mut self,
        p: &mut Panel<'_>,
        r: Rect,
        node: &mut Node,
        show: &mut impl FnMut(&mut Panel<'_>, usize, Rect),
    ) {
        if r.w < 1. || r.h < 1. {
            return;
        }
        match node {
            Node::Split {
                edge,
                fraction,
                children,
            } => {
                self.divider += 1;
                let (a, b) = p.split_target((self.id, self.divider), r, *edge, fraction);
                self.draw(p, a, &mut children[0], show);
                self.draw(p, b, &mut children[1], show);
            }
            Node::Stack { tabs, active } => {
                let w = r.w / tabs.len() as f32;
                let h = r.h.min(30.);
                let (x, y) = p.state.pointer;
                for (i, &tab) in tabs.iter().enumerate() {
                    let header = Rect::new(r.x + i as f32 * w, r.y, w, h);
                    if self.header(p, tab, header, tab == *active) {
                        *active = tab
                    }
                    if contains(header, (x, y)) {
                        self.over_header = true;
                        let after = x > header.center().0;
                        let line = Rect::new(
                            if after { header.x + w - 4. } else { header.x },
                            header.y,
                            4.,
                            h,
                        );
                        self.drop = Some((
                            tab,
                            if after {
                                Placement::After
                            } else {
                                Placement::Before
                            },
                            line,
                        ));
                    }
                }
                let body = Rect::new(r.x, r.y + h, r.w, r.h - h);
                if contains(body, (x, y)) {
                    let dx = (x - body.x) / body.w;
                    let dy = (y - body.y) / body.h;
                    let edge = if dx < 0.2 {
                        Some(Dock::Left)
                    } else if dx > 0.8 {
                        Some(Dock::Right)
                    } else if dy < 0.2 {
                        Some(Dock::Top)
                    } else if dy > 0.8 {
                        Some(Dock::Bottom)
                    } else {
                        None
                    };
                    self.drop = Some(match edge {
                        Some(edge) => (
                            tabs.iter()
                                .copied()
                                .find(|&t| Some((self.id, t)) != p.state.drag.or(p.state.down))
                                .unwrap_or(*active),
                            Placement::Split(edge, 0.5),
                            edge.parts(body, 0.5).0,
                        ),
                        None => (*tabs.last().unwrap(), Placement::After, body),
                    });
                }
                if body.h > 0. {
                    p.hit((self.id, usize::MAX - *active), body);
                    show(p, *active, body)
                }
            }
        }
    }
    fn header(&self, p: &mut Panel<'_>, tab: usize, r: Rect, active: bool) -> bool {
        let key = (self.id, tab);
        let click = p.hit(key, r);
        p.fill(
            r,
            5.,
            if p.hot(key, r) {
                p.theme.hover
            } else {
                p.theme.surface
            },
        );
        p.text(
            r,
            self.labels.get(tab).copied().unwrap_or("?"),
            if active || click {
                p.theme.accent
            } else {
                p.theme.muted
            },
            13.,
            Align::Center,
        );
        click
    }
}

impl Widgets {
    /// Whether the pointer is over the panel body or any of its child controls.
    pub fn over_dock(&self, id: u64, tab: usize) -> bool {
        self.hits
            .iter()
            .rev()
            .find(|h| h.key.0 == id && contains(h.bounds, self.pointer))
            .is_some_and(|h| h.key.1 == usize::MAX - tab)
    }
}
impl Panel<'_> {
    /// Call once per frame. Drag headers to reorder or split, Shift-drag to float.
    /// A floating header moves its window. Drag it onto a dock header to reattach.
    pub fn dock_area(
        &mut self,
        id: u64,
        r: Rect,
        layout: &mut DockLayout,
        labels: &[&str],
        mut show: impl FnMut(&mut Panel<'_>, usize, Rect),
    ) {
        if r.w < 1. || r.h < 1. {
            return;
        }
        let mut area = Area {
            id,
            labels,
            divider: labels.len(),
            drop: None,
            over_header: false,
        };
        area.draw(self, r, &mut layout.root, &mut show);
        let (x, y) = self.state.pointer;
        let (dx, dy) = (x - self.state.pressed_at.0, y - self.state.pressed_at.1);
        let drag = self
            .state
            .drag
            .or(self.state.down)
            .filter(|&(key, tab)| key == id && tab < labels.len() && dx.hypot(dy) > 4.)
            .map(|(_, t)| t);
        let released = self.state.down.is_none();
        let mut moving = None;
        for f in &mut layout.floating {
            let [ox, oy, mut w, mut h] = f.bounds;
            let grip = (id, 2 * labels.len() + f.tab + 1);
            let left = r.x + ox.clamp(0., (r.w - w).max(0.));
            let top = r.y + oy.clamp(0., (r.h - h).max(0.));
            if self.state.drag == Some(grip) {
                w = x - left + 6.;
                h = y - top + 6.;
            }
            w = w.clamp(160., f32::MAX).min(r.x + r.w - left);
            h = h.clamp(120., f32::MAX).min(r.y + r.h - top);
            if self.state.drag == Some(grip) {
                f.bounds = [left - r.x, top - r.y, w, h]
            }
            let bounds = Rect::new(left, top, w, h);
            self.hit((id, usize::MAX - f.tab), bounds);
            self.fill(bounds, 7., self.theme.dark);
            area.header(self, f.tab, Rect::new(left, top, w, h.min(30.)), true);
            if h > 42. {
                show(self, f.tab, Rect::new(left, top + 30., w, h - 42.))
            }
            let handle = Rect::new(left + w - 12., top + h - 12., 12., 12.);
            self.hit(grip, handle);
            self.fill(handle, 3., self.theme.accent);
            if drag == Some(f.tab) {
                moving = Some(Rect::new(left + dx, top + dy, w, h))
            } else if contains(bounds, (x, y)) {
                area.drop = None
            }
        }
        if let Some(tab) = drag {
            let dock = area.drop.filter(|(target, _, _)| {
                *target != tab && !self.state.shift && (moving.is_none() || area.over_header)
            });
            if let Some((target, placement, preview)) = dock {
                if released {
                    layout.place(tab, target, placement);
                } else {
                    self.state.dock_preview = Some(preview)
                }
            } else if moving.is_some() || self.state.shift {
                let mut float = moving.unwrap_or(Rect::new(x - 140., y - 15., 280., 590.));
                float.x = float.x.clamp(r.x, r.x + (r.w - float.w).max(0.));
                float.y = float.y.clamp(r.y, r.y + (r.h - float.h).max(0.));
                if released {
                    float.x -= r.x;
                    float.y -= r.y;
                    layout.float(tab, float);
                } else {
                    self.state.dock_preview = Some(float)
                }
            }
        }
    }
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
impl Panel<'_> {
    /// Draw only the layout belonging to this host window, with global tab labels.
    pub fn dock_window(
        &mut self,
        id: u64,
        r: Rect,
        windows: &mut DockWindows,
        slot: usize,
        labels: &[&str],
        show: impl FnMut(&mut Panel<'_>, usize, Rect),
    ) {
        if let Some(layout) = windows.layouts.get_mut(&slot) {
            self.dock_area(id, r, layout, labels, show)
        }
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
