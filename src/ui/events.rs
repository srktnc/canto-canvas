//! Input routing for a retained tree. Keep one dispatcher per view.
//! Register on the empty id to observe the root, even when it has a name.
use super::{Action, Pointer, Ui};
use std::collections::HashMap;
pub use winit::keyboard::{Key, ModifiersState, NamedKey};

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum EventPhase {
    Capture,
    Bubble,
}

#[derive(Debug, PartialEq)]
pub enum EventKind {
    PointerDown(f32, f32),
    PointerMove(f32, f32),
    PointerUp(f32, f32),
    PointerCancel,
    DragStart,
    Drop { source: String, x: f32, y: f32 },
    FileDrop(std::path::PathBuf),
    PointerEnter,
    PointerLeave,
    ContextMenu(f32, f32),
    DoubleClick,
    Animation(super::animation::AnimationEvent),
    Resize(f32, f32),
    Drag { x: f32, y: f32, dx: f32, dy: f32 },
    Wheel(f32, f32),
    KeyDown(Key, ModifiersState),
    KeyUp(Key, ModifiersState),
    Focus,
    Blur,
    Click,
    Slide(f32),
    Custom(String, String),
    Mount,
    Update,
    Unmount,
}

/// Capture walks from root to target. Bubble visits the same nodes in reverse.
pub struct Event {
    pub kind: EventKind,
    pub target: String,
    pub current_target: String,
    pub phase: EventPhase,
    stopped: bool,
    prevented: bool,
}
impl Event {
    /// Finish listeners on this node, then stop walking the tree.
    pub fn stop_propagation(&mut self) {
        self.stopped = true
    }
    /// Suppress the default behavior of raw pointer, wheel or key input.
    /// Click, Slide, focus and lifecycle events report completed changes.
    pub fn prevent_default(&mut self) {
        self.prevented = true
    }
    pub fn default_prevented(&self) -> bool {
        self.prevented
    }
}

type Listener = (EventPhase, Box<dyn FnMut(&mut Event, &mut Ui)>);
#[derive(Default)]
pub struct Events {
    listeners: HashMap<String, Vec<Listener>>,
    capture: Option<(usize, f32, f32)>,
    drag_origin: Option<(f32, f32)>,
    dragging: bool,
    trap: Option<String>,
    hovered: Option<usize>,
    last_click: Option<(usize, f32, f32, super::Instant)>,
}

impl Ui {
    pub fn focused_id(&self) -> Option<&str> {
        self.focus.map(|i| self.elements[i].id.as_str())
    }
    pub(super) fn interactive(&self, i: usize) -> bool {
        std::iter::successors(Some(i), |&j| self.elements[j].parent).all(|j| {
            let e = &self.elements[j];
            !e.disabled && !e.style.hidden && e.style.layout.display != taffy::Display::None
        })
    }
}

impl Events {
    pub fn on(
        &mut self,
        id: impl Into<String>,
        phase: EventPhase,
        f: impl FnMut(&mut Event, &mut Ui) + 'static,
    ) {
        self.listeners
            .entry(id.into())
            .or_default()
            .push((phase, Box::new(f)));
    }

    fn dispatch(&mut self, ui: &mut Ui, target: usize, kind: EventKind) -> bool {
        if self.listeners.is_empty() {
            return true;
        }
        let Some(element) = ui.elements.get(target) else {
            return false;
        };
        let mut event = Event {
            kind,
            target: element.id.clone(),
            current_target: String::new(),
            phase: EventPhase::Capture,
            stopped: false,
            prevented: false,
        };
        let path: Vec<_> =
            std::iter::successors(Some(target), |&i| ui.elements[i].parent).collect();
        for phase in [EventPhase::Capture, EventPhase::Bubble] {
            event.phase = phase;
            for offset in 0..path.len() {
                let i = path[if phase == EventPhase::Capture {
                    path.len() - 1 - offset
                } else {
                    offset
                }];
                let Some(e) = ui.elements.get(i) else {
                    return false;
                };
                event.current_target.clone_from(&e.id);
                let id = event.current_target.clone();
                let mut visit = |id: &str| {
                    if let Some(handlers) = self.listeners.get_mut(id) {
                        for (p, f) in handlers {
                            if *p == phase {
                                f(&mut event, ui);
                            }
                        }
                    }
                };
                if i == 0 {
                    visit("");
                }
                if !id.is_empty() {
                    visit(&id);
                }
                if event.stopped {
                    return !event.prevented;
                }
            }
        }
        !event.prevented
    }

    /// Emit a named application event. Returns false on a missing target or veto.
    pub fn emit(&mut self, ui: &mut Ui, id: &str, name: &str, detail: impl Into<String>) -> bool {
        let target = if id.is_empty() {
            0
        } else if let Some(&i) = ui.index.get(id) {
            i
        } else {
            return false;
        };
        self.dispatch(ui, target, EventKind::Custom(name.into(), detail.into()))
    }
    pub(crate) fn lifecycle(&mut self, ui: &mut Ui, kind: EventKind) {
        self.dispatch(ui, 0, kind);
    }
    // Child lifecycle notifications are local. Root observers receive one
    // component event regardless of how many rows are added or removed.
    pub(crate) fn child_lifecycle(&mut self, ui: &mut Ui, other: Option<&Ui>, kind: EventKind) {
        if self.listeners.is_empty() {
            return;
        }
        let mount = kind == EventKind::Mount;
        let count = ui.elements.len();
        for offset in 1..count {
            let index = if mount { offset } else { count - offset };
            let id = &ui.elements[index].id;
            if id.is_empty() || other.is_some_and(|prev| ui.same_node(prev, id)) {
                continue;
            }
            let Some(listeners) = self.listeners.get_mut(id) else {
                continue;
            };
            let mut event = Event {
                kind: if mount {
                    EventKind::Mount
                } else {
                    EventKind::Unmount
                },
                target: id.clone(),
                current_target: id.clone(),
                phase: EventPhase::Capture,
                stopped: false,
                prevented: false,
            };
            for phase in [EventPhase::Capture, EventPhase::Bubble] {
                event.phase = phase;
                for (p, handler) in listeners.iter_mut() {
                    if *p == phase {
                        handler(&mut event, ui);
                    }
                }
                if event.stopped {
                    break;
                }
            }
        }
    }

    pub(crate) fn before_replace(&mut self, old: &mut Ui, next: &mut Ui) {
        // A drag can trigger a render on every move. Follow its named target
        // across shifts in preorder, or cancel against the old tree.
        self.last_click = None;
        self.leave(old);
        if let Some((i, x, y)) = self.capture {
            let id = &old.elements[i].id;
            if old.same_node(next, id) && next.interactive(next.index[id]) {
                let j = next.index[id];
                self.capture = Some((j, x, y));
                if old.pressed == Some(i) {
                    next.pressed = Some(j);
                }
            } else {
                self.cancel(old);
            }
        }
        if let Some(i) = old.focus
            && next.focus.is_none_or(|j| !next.interactive(j))
        {
            next.focus = None;
            self.dispatch(old, i, EventKind::Blur);
        }
        if self.trap.is_some() && !(0..next.elements.len()).any(|i| self.focusable(next, i)) {
            self.trap = None;
        }
        self.child_lifecycle(old, Some(next), EventKind::Unmount);
    }

    pub(super) fn in_scope(&self, ui: &Ui, i: usize) -> bool {
        self.trap.as_ref().is_none_or(|id| {
            ui.index
                .get(id)
                .is_some_and(|&j| (j..ui.elements[j].subtree_end).contains(&i))
        })
    }
    fn focusable(&self, ui: &Ui, i: usize) -> bool {
        matches!(ui.elements[i].tag.as_str(), "Button" | "Slider")
            && self.in_scope(ui, i)
            && ui.interactive(i)
    }
    fn next_tab(&self, ui: &Ui, from: Option<usize>, backwards: bool) -> Option<usize> {
        // Only cache static XML ordering. Visibility, modal scope and enabled
        // state must still be checked against the live tree on every visit.
        let rank = |i: usize| {
            let n = ui
                .attribute(i, "tabindex")
                .and_then(|s| s.parse::<i32>().ok())
                .unwrap_or(0);
            (n <= 0, n.max(0), i)
        };
        let order = ui.cascade.tabs.get_or_init(|| {
            let mut indices: Vec<_> = (0..ui.elements.len())
                .filter(|&i| {
                    matches!(ui.elements[i].tag.as_str(), "Button" | "Slider")
                        && !ui
                            .attribute(i, "tabindex")
                            .and_then(|s| s.parse::<i32>().ok())
                            .is_some_and(|x| x < 0)
                })
                .collect();
            indices.sort_by_cached_key(|&i| rank(i));
            indices
        });
        let n = order.len();
        let start = from.map_or(if backwards { n } else { 0 }, |i| {
            let current = rank(i);
            order.partition_point(|&j| {
                if backwards {
                    rank(j) < current
                } else {
                    rank(j) <= current
                }
            })
        });
        (0..n)
            .map(|step| {
                let index = if backwards {
                    start + n - 1 - step
                } else {
                    start + step
                };
                order[index % n]
            })
            .find(|&i| self.focusable(ui, i))
    }
    pub(super) fn changed_focus(&mut self, ui: &mut Ui, old: Option<usize>) {
        if old != ui.focus {
            ui.revision = super::revision();
            if let Some(i) = old {
                self.dispatch(ui, i, EventKind::Blur);
            }
            if let Some(i) = ui.focus {
                self.dispatch(ui, i, EventKind::Focus);
            }
        }
    }
    pub fn focus(&mut self, ui: &mut Ui, id: &str) -> bool {
        let Some(&i) = ui.index.get(id) else {
            return false;
        };
        if !self.focusable(ui, i) {
            return false;
        }
        ui.focus_visible = true;
        let old = ui.focus.replace(i);
        self.changed_focus(ui, old);
        true
    }
    /// Restrict focus and pointer input to one subtree, e.g. an open dialog.
    /// Reject unknown ids and empty traps without changing the previous trap.
    pub fn trap_focus(&mut self, ui: &mut Ui, id: Option<&str>) -> bool {
        let Some(id) = id else {
            self.trap = None;
            return true;
        };
        if !ui.index.contains_key(id) {
            return false;
        }
        let old = self.trap.replace(id.into());
        let Some(first) = self.next_tab(ui, None, false) else {
            self.trap = old;
            return false;
        };
        self.cancel(ui);
        ui.focus_visible = true;
        if ui.focus.is_none_or(|i| !self.focusable(ui, i)) {
            let before = ui.focus.replace(first);
            self.changed_focus(ui, before);
        }
        true
    }
    pub(super) fn notify_action(&mut self, ui: &mut Ui, action: &Action) {
        let (id, kind) = match action {
            Action::Click(id) => (id, EventKind::Click),
            Action::Slide(id, v) => (id, EventKind::Slide(*v)),
        };
        if let Some(&i) = ui.index.get(id) {
            ui.revision = super::revision();
            self.dispatch(ui, i, kind);
        }
    }
    /// Drain the queue after a frame, before the next layout. Handlers may
    /// change the tree, so dispatch from a snapshot of the current events.
    pub fn animations(&mut self, ui: &mut Ui) -> bool {
        if self.listeners.is_empty() {
            drop(ui.drain_animation_events());
            return false;
        }
        let pending: Vec<_> = ui.drain_animation_events().collect();
        let any = !pending.is_empty();
        for event in pending {
            self.dispatch(ui, event.index, EventKind::Animation(event));
        }
        any
    }
    pub fn context_menu(&mut self, ui: &mut Ui, x: f32, y: f32) -> bool {
        let Some(target) = ui.inspect_at(x, y) else {
            return false;
        };
        self.last_click = None;
        self.in_scope(ui, target)
            && ui.interactive(target)
            && self.dispatch(ui, target, EventKind::ContextMenu(x, y))
    }
    fn hover(&mut self, ui: &mut Ui, next: Option<usize>) {
        if self.hovered == next {
            return;
        }
        if let Some(old) = self.hovered.take() {
            self.dispatch(ui, old, EventKind::PointerLeave);
        }
        self.hovered = next;
        if let Some(i) = next {
            self.dispatch(ui, i, EventKind::PointerEnter);
        }
    }
    pub fn leave(&mut self, ui: &mut Ui) {
        self.hover(ui, None);
        ui.hover = None;
        ui.cascade.hovered = None;
    }
    fn drop_target(&self, ui: &Ui, hit: Option<usize>) -> Option<usize> {
        let index = hit?;
        if !ui.interactive(index) || !self.in_scope(ui, index) {
            return None;
        }
        std::iter::successors(Some(index), |&i| ui.elements[i].parent)
            .find(|&i| self.in_scope(ui, i) && ui.attribute(i, "dropzone") == Some("true"))
    }
    /// Deliver a path to the nearest enabled drop zone. The host decides
    /// whether to open it. No file is read by event routing.
    pub fn drop_file(&mut self, ui: &mut Ui, x: f32, y: f32, path: std::path::PathBuf) -> bool {
        let Some(target) = self.drop_target(ui, ui.inspect_at(x, y)) else {
            return false;
        };
        self.dispatch(ui, target, EventKind::FileDrop(path))
    }
    pub fn cancel(&mut self, ui: &mut Ui) {
        self.dragging = false;
        self.drag_origin = None;
        self.last_click = None;
        self.leave(ui);
        ui.cancel();
        if let Some((i, _, _)) = self.capture.take() {
            self.dispatch(ui, i, EventKind::PointerCancel);
        }
    }
    /// A down captures the hit node until up or cancellation, including drags
    /// outside its bounds. Button activation still requires a release inside.
    pub fn pointer(&mut self, ui: &mut Ui, x: f32, y: f32, phase: Pointer) -> Option<Action> {
        if phase == Pointer::Down && self.capture.is_some() {
            self.cancel(ui);
        }
        let hit = ui.inspect_at(x, y);
        self.hover(
            ui,
            hit.filter(|&i| self.in_scope(ui, i) && ui.interactive(i)),
        );
        let target = self.capture.map(|c| c.0).or(hit).unwrap_or(0);
        if target >= ui.elements.len() || !self.in_scope(ui, target) || !ui.interactive(target) {
            self.cancel(ui);
            return None;
        }
        let kind = match phase {
            Pointer::Down => EventKind::PointerDown(x, y),
            Pointer::Move => EventKind::PointerMove(x, y),
            Pointer::Up => EventKind::PointerUp(x, y),
        };
        if !self.dispatch(ui, target, kind) {
            if phase == Pointer::Up {
                self.cancel(ui);
            }
            return None;
        }
        match phase {
            Pointer::Down => {
                self.capture = Some((target, x, y));
                self.drag_origin = (ui.attribute(target, "draggable") == Some("true")
                    && !ui.elements[target].id.is_empty())
                .then_some((x, y));
            }
            Pointer::Move => {
                if let Some((i, px, py)) = self.capture {
                    self.capture = Some((i, x, y));
                    if self
                        .drag_origin
                        .is_some_and(|(a, b)| (x - a).hypot(y - b) >= 4.)
                    {
                        self.drag_origin = None;
                        self.dragging = self.dispatch(ui, i, EventKind::DragStart);
                    }
                    if !self.dispatch(
                        ui,
                        i,
                        EventKind::Drag {
                            x,
                            y,
                            dx: x - px,
                            dy: y - py,
                        },
                    ) {
                        return None;
                    }
                }
            }
            Pointer::Up => {
                self.capture = None;
                self.drag_origin = None;
                if std::mem::take(&mut self.dragging) {
                    self.last_click = None;
                    ui.cancel();
                    if let Some(dest) = self.drop_target(ui, hit) {
                        let source = ui.elements[target].id.clone();
                        self.dispatch(ui, dest, EventKind::Drop { source, x, y });
                    }
                    return None;
                }
            }
        }
        let old = ui.focus;
        let release = phase == Pointer::Up;
        let action = ui.pointer(x, y, phase);
        if self.trap.is_some() && ui.focus.is_none_or(|i| !self.focusable(ui, i)) {
            ui.focus = old;
        }
        self.changed_focus(ui, old);
        if let Some(a) = &action {
            self.notify_action(ui, a);
        }
        if let Some(Action::Click(id)) = &action
            && let Some(&i) = ui.index.get(id)
        {
            let now = super::Instant::now();
            if self.last_click.is_some_and(|(last, px, py, t)| {
                last == i
                    && (x - px).hypot(y - py) <= 4.
                    && now.duration_since(t) <= std::time::Duration::from_millis(400)
            }) {
                self.last_click = None;
                self.dispatch(ui, i, EventKind::DoubleClick);
            } else {
                self.last_click = Some((i, x, y, now));
            }
        } else if release {
            self.last_click = None;
        }
        action
    }
    pub fn wheel(&mut self, ui: &mut Ui, x: f32, y: f32, dx: f32, dy: f32) -> bool {
        let Some(i) = ui.inspect_at(x, y) else {
            return false;
        };
        self.in_scope(ui, i)
            && self.dispatch(ui, i, EventKind::Wheel(dx, dy))
            && ui.scroll(x, y, dx, dy)
    }
    pub fn key(
        &mut self,
        ui: &mut Ui,
        key: Key,
        modifiers: ModifiersState,
        down: bool,
    ) -> Option<Action> {
        let target = ui.focus.unwrap_or(0);
        if !down {
            self.dispatch(ui, target, EventKind::KeyUp(key, modifiers));
            return None;
        }
        if !self.dispatch(ui, target, EventKind::KeyDown(key.clone(), modifiers)) {
            return None;
        }
        ui.focus_visible = true;
        if key == Key::Named(NamedKey::Tab) {
            let old = ui.focus;
            ui.focus = self.next_tab(ui, old, modifiers.shift_key());
            self.changed_focus(ui, old);
            return None;
        }
        if key == Key::Named(NamedKey::Escape) {
            self.cancel(ui);
            return None;
        }
        let i = ui.focus?;
        if !self.focusable(ui, i) {
            return None;
        }
        let e = &mut ui.elements[i];
        let action = match (e.tag.as_str(), key) {
            ("Button", Key::Named(NamedKey::Enter | NamedKey::Space)) => {
                Action::Click(e.id.clone())
            }
            ("Slider", Key::Named(name)) => {
                e.value = match name {
                    NamedKey::ArrowRight | NamedKey::ArrowUp => e.value + 0.05,
                    NamedKey::ArrowLeft | NamedKey::ArrowDown => e.value - 0.05,
                    NamedKey::Home => 0.,
                    NamedKey::End => 1.,
                    _ => return None,
                }
                .clamp(0., 1.);
                Action::Slide(e.id.clone(), e.value)
            }
            _ => return None,
        };
        self.notify_action(ui, &action);
        Some(action)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::{cell::RefCell, rc::Rc};
    fn view() -> Ui {
        let mut ui = Ui::parse("<Window><Button id='save'>Save</Button><Box id='dialog'><Button id='bad' disabled='true'/><Button id='ok'/><Slider id='level'/></Box><Box id='gone'><Button id='hidden'/></Box></Window>", "Button,Slider{width:100px;height:30px}#gone{display:none}").unwrap();
        ui.layout(300., 300.);
        ui
    }
    #[test]
    fn route_order_and_prevention() {
        let mut ui = view();
        let mut ev = Events::default();
        let log = Rc::new(RefCell::new(vec![]));
        for id in ["", "dialog", "ok"] {
            for phase in [EventPhase::Capture, EventPhase::Bubble] {
                let seen = log.clone();
                ev.on(id, phase, move |e, _| {
                    seen.borrow_mut().push(id);
                    if phase == EventPhase::Bubble && id == "dialog" {
                        e.prevent_default();
                        e.stop_propagation();
                    }
                });
            }
        }
        assert!(!ev.emit(&mut ui, "ok", "submit", "yes"));
        assert_eq!(*log.borrow(), ["", "dialog", "ok", "ok", "dialog"]);
    }
    #[test]
    fn keyboard_focus_is_modal_and_skips_disabled_and_hidden() {
        let mut ui = view();
        let mut ev = Events::default();
        assert!(ev.trap_focus(&mut ui, Some("dialog")));
        assert_eq!(ui.focused_id(), Some("ok"));
        assert!(!ev.focus(&mut ui, "save"));
        assert!(!ev.trap_focus(&mut ui, Some("gone")));
        ev.key(
            &mut ui,
            Key::Named(NamedKey::Tab),
            ModifiersState::SHIFT,
            true,
        );
        assert_eq!(ui.focused_id(), Some("level"));
        assert_eq!(
            ev.key(
                &mut ui,
                Key::Named(NamedKey::ArrowUp),
                ModifiersState::empty(),
                true
            ),
            Some(Action::Slide("level".into(), 0.05))
        );
        ev.trap_focus(&mut ui, None);
        ev.key(
            &mut ui,
            Key::Named(NamedKey::Tab),
            ModifiersState::empty(),
            true,
        );
        assert_eq!(ui.focused_id(), Some("save"));
        ev.on("", EventPhase::Capture, |e, _| e.prevent_default());
        assert_eq!(
            ev.key(
                &mut ui,
                Key::Named(NamedKey::Enter),
                ModifiersState::empty(),
                true
            ),
            None
        );
    }
    #[test]
    fn drag_outside_and_cancel() {
        let mut ui = view();
        let mut ev = Events::default();
        let log = Rc::new(RefCell::new(vec![]));
        let seen = log.clone();
        ev.on("save", EventPhase::Bubble, move |e, _| match e.kind {
            EventKind::Drag { dx, .. } => seen.borrow_mut().push(dx),
            EventKind::PointerCancel => seen.borrow_mut().push(0.),
            _ => (),
        });
        let (x, y) = ui.get("save").unwrap().bounds.center();
        ev.pointer(&mut ui, x, y, Pointer::Down);
        ev.pointer(&mut ui, x + 400., y, Pointer::Move);
        ev.cancel(&mut ui);
        assert_eq!(ev.pointer(&mut ui, x, y, Pointer::Up), None);
        assert_eq!(*log.borrow(), [400., 0.]);
    }
}

#[test]
fn hover_context_and_animation_notify_the_same_target() {
    use std::{cell::RefCell, rc::Rc, time::Duration};
    let mut ui = Ui::parse(
        "<Window><Button id='a'/></Window>",
        "Button{height:32px;animation:fade 1s linear}@keyframes fade{from{opacity:0}to{opacity:1}}",
    )
    .unwrap();
    ui.try_layout(200., 200.).unwrap();
    let mut events = Events::default();
    let log = Rc::new(RefCell::new(vec![]));
    let seen = log.clone();
    events.on("a", EventPhase::Bubble, move |e, _| {
        let value = match e.kind {
            EventKind::PointerEnter => "enter",
            EventKind::PointerLeave => "leave",
            EventKind::ContextMenu(..) => "context",
            EventKind::Animation(_) => "animation",
            _ => return,
        };
        seen.borrow_mut().push(value);
    });
    events.pointer(&mut ui, 8., 8., Pointer::Move);
    events.pointer(&mut ui, 9., 8., Pointer::Move);
    events.context_menu(&mut ui, 9., 8.);
    events.leave(&mut ui);
    ui.advance_animations(Duration::ZERO);
    assert!(events.animations(&mut ui));
    assert!(!events.animations(&mut ui));
    assert_eq!(*log.borrow(), ["enter", "context", "leave", "animation"]);
}

#[test]
fn drag_to_nested_zone_cancels_click_and_respects_scope() {
    use std::{cell::RefCell, rc::Rc};
    let mut ui=Ui::parse("<Window><Button id='from' draggable='true'/><Box id='to' dropzone='true'><Text>Here</Text></Box></Window>","Button,Box,Text{height:40px}").unwrap();
    ui.layout(200., 120.);
    let log = Rc::new(RefCell::new(Vec::new()));
    let seen = log.clone();
    let mut events = Events::default();
    events.on("to", EventPhase::Bubble, move |event, _| {
        match &event.kind {
            EventKind::Drop { source, .. } => seen.borrow_mut().push(source.clone()),
            EventKind::FileDrop(path) => seen.borrow_mut().push(path.display().to_string()),
            _ => (),
        }
    });
    for cancel in [true, false] {
        events.pointer(&mut ui, 10., 10., Pointer::Down);
        events.pointer(&mut ui, 10., 50., Pointer::Move);
        if cancel {
            events.cancel(&mut ui)
        }
        assert!(events.pointer(&mut ui, 10., 50., Pointer::Up).is_none());
    }
    assert!(events.drop_file(&mut ui, 10., 50., "picture.png".into()));
    assert!(events.trap_focus(&mut ui, Some("from")));
    assert!(!events.drop_file(&mut ui, 10., 50., "blocked".into()));
    assert_eq!(*log.borrow(), ["from", "picture.png"]);
}

#[test]
fn cached_tab_order_tracks_visibility_and_traps() {
    let mut ui = Ui::parse(
        "<Window><Button id='a'/><Button id='b'/><Button id='c'/></Window>",
        ".gone{display:none}",
    )
    .unwrap();
    let mut events = Events::default();
    ui.layout(200., 160.);
    events.key(
        &mut ui,
        Key::Named(NamedKey::Tab),
        ModifiersState::empty(),
        true,
    );
    ui.set_class("b", "gone");
    ui.layout(200., 160.);
    events.key(
        &mut ui,
        Key::Named(NamedKey::Tab),
        ModifiersState::empty(),
        true,
    );
    assert_eq!(ui.focused_id(), Some("c"));
    assert!(events.trap_focus(&mut ui, Some("a")));
    assert_eq!(ui.focused_id(), Some("a"));
}
