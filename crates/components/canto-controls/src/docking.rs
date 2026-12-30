//! Panel adapters for dockable workspaces.
use super::*;
pub use canto_widgets::{DockLayout, DockWindows, Placement};
use canto_widgets::{DockView, NodeRef};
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
        node: NodeRef<'_>,
        show: &mut impl FnMut(&mut Panel<'_>, usize, Rect),
    ) {
        if r.w < 1. || r.h < 1. {
            return;
        }
        match node.view() {
            DockView::Split {
                edge,
                fraction,
                children: [first, second],
            } => {
                self.divider += 1;
                let (a, b) = p.split_target((self.id, self.divider), r, edge, fraction);
                self.draw(p, a, first, show);
                self.draw(p, b, second, show);
            }
            DockView::Stack { tabs, active } => {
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
        area.draw(self, r, layout.root_mut(), &mut show);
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
        for (tab, coords) in layout.floating_mut() {
            let [ox, oy, mut w, mut h] = *coords;
            let grip = (id, 2 * labels.len() + tab + 1);
            let left = r.x + ox.clamp(0., (r.w - w).max(0.));
            let top = r.y + oy.clamp(0., (r.h - h).max(0.));
            if self.state.drag == Some(grip) {
                w = x - left + 6.;
                h = y - top + 6.;
            }
            w = w.clamp(160., f32::MAX).min(r.x + r.w - left);
            h = h.clamp(120., f32::MAX).min(r.y + r.h - top);
            if self.state.drag == Some(grip) {
                *coords = [left - r.x, top - r.y, w, h]
            }
            let bounds = Rect::new(left, top, w, h);
            self.hit((id, usize::MAX - tab), bounds);
            self.fill(bounds, 7., self.theme.dark);
            area.header(self, tab, Rect::new(left, top, w, h.min(30.)), true);
            if h > 42. {
                show(self, tab, Rect::new(left, top + 30., w, h - 42.))
            }
            let handle = Rect::new(left + w - 12., top + h - 12., 12., 12.);
            self.hit(grip, handle);
            self.fill(handle, 3., self.theme.accent);
            if drag == Some(tab) {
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
        if let Some(layout) = windows.layout_mut(slot) {
            self.dock_area(id, r, layout, labels, show)
        }
    }
}

/// Transfer data owned by the host for the lifetime of one native drag.
/// Drop it to cancel. A drop rechecks the current layout.
#[derive(Clone, Copy)]
pub struct DockDrag {
    source: usize,
    tab: usize,
}
impl DockDrag {
    pub fn tab(self) -> usize {
        self.tab
    }
}
impl Widgets {
    /// Call on the source after a cursor move, before native capture changes.
    pub fn dock_drag(&self, id: u64, slot: usize, tab_count: usize) -> Option<DockDrag> {
        let (key, tab) = self.down?;
        let distance =
            (self.pointer.0 - self.pressed_at.0).hypot(self.pointer.1 - self.pressed_at.1);
        (key == id && tab < tab_count && distance > 4.).then_some(DockDrag { source: slot, tab })
    }
    /// Supply destination-local logical coordinates on hover and release.
    /// Uses the destination's last hit map, including its split stack bounds.
    pub fn receive_tab(
        &mut self,
        id: u64,
        destination: usize,
        windows: &mut DockWindows,
        drag: DockDrag,
        point: (f32, f32),
        released: bool,
    ) -> bool {
        self.dock_preview = None;
        if destination == drag.source {
            return false;
        }
        let Some(hit) = self
            .hits
            .iter()
            .rev()
            .find(|h| h.key.0 == id && contains(h.bounds, point))
        else {
            return false;
        };
        let r = hit.bounds;
        let part = hit.key.1;
        let (tab, placement, rect) = if part > usize::MAX / 2 {
            let dx = (point.0 - r.x) / r.w;
            let dy = (point.1 - r.y) / r.h;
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
            match edge {
                Some(edge) => (
                    usize::MAX - part,
                    Placement::Split(edge, 0.5),
                    edge.parts(r, 0.5).0,
                ),
                None => (usize::MAX - part, Placement::After, r),
            }
        } else {
            let after = point.0 > r.center().0;
            (
                part,
                if after {
                    Placement::After
                } else {
                    Placement::Before
                },
                Rect::new(if after { r.x + r.w - 4. } else { r.x }, r.y, 4., r.h),
            )
        };
        let transfer = |w: &mut DockWindows| {
            w.transfer(drag.source, destination, drag.tab, Some((tab, placement)))
        };
        if released {
            return transfer(windows);
        }
        if !transfer(&mut windows.clone()) {
            return false;
        }
        self.dock_preview = Some(rect);
        true
    }
}
#[test]
fn cross_window_drop_preview_and_release() {
    let mut w = DockWindows::new(3);
    assert!(w.transfer(0, 1, 2, None));
    let mut source = Widgets::default();
    let mut dest = Widgets::default();
    source.hits.push(Hit {
        key: (1, 1),
        bounds: Rect::new(0., 0., 120., 30.),
    });
    dest.hits.push(Hit {
        key: (9, usize::MAX - 2),
        bounds: Rect::new(0., 30., 400., 300.),
    });
    source.pointer(10., 10., Pointer::Down);
    assert!(source.dock_drag(1, 0, 3).is_none());
    source.pointer(24., 10., Pointer::Move);
    let drag = source.dock_drag(1, 0, 3).unwrap();
    let old = w.clone();
    assert!(dest.receive_tab(9, 1, &mut w, drag, (30., 60.), false));
    assert!(dest.dock_preview.unwrap().w < 200.);
    assert_eq!(w, old);
    assert!(dest.receive_tab(9, 1, &mut w, drag, (30., 60.), true));
    assert!(!dest.receive_tab(9, 1, &mut w, drag, (30., 60.), true));
    assert!(DockWindows::from_json(&w.to_json(), 3).is_ok());
}
