//! Input vocabulary, listener registration and retained-tree event routing.
#[derive(PartialEq, Debug)]
pub enum Action {
    Click(String),
    Slide(String, f32),
}
#[derive(PartialEq, Debug)]
pub enum Pointer {
    Move,
    Down,
    Up,
}
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum AnimationKind {
    Start,
    Iteration,
    End,
    Cancel,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct AnimationEvent {
    /// Preorder index in the UI element stream, including anonymous elements.
    pub index: usize,
    /// Zero-based position in the element's CSS animation list.
    pub slot: usize,
    pub name: String,
    pub kind: AnimationKind,
    /// Zero-based cycle. A fractional final cycle retains its own index.
    pub iteration: u64,
}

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
    Animation(AnimationEvent),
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

type Listener<T> = (EventPhase, Box<dyn FnMut(&mut Event, &mut T)>);

/// Indices must form an acyclic tree rooted at index zero. An empty ID
/// denotes an anonymous node. Root listeners also observe the empty ID.
pub trait EventTree {
    fn event_id(&self, index: usize) -> Option<&str>;
    fn parent(&self, index: usize) -> Option<usize>;
}

/// Listener storage lives outside the tree so callbacks can mutate the view.
pub struct Listeners<T> {
    listeners: HashMap<String, Vec<Listener<T>>>,
}
impl<T> Default for Listeners<T> {
    fn default() -> Self {
        Self {
            listeners: HashMap::new(),
        }
    }
}
impl<T: EventTree> Listeners<T> {
    pub fn is_empty(&self) -> bool {
        self.listeners.is_empty()
    }
    /// Deliver only to the target, for local lifecycle notifications.
    pub fn local(&mut self, ui: &mut T, index: usize, kind: EventKind) {
        let Some(id) = ui.event_id(index) else {
            return;
        };
        let Some(listeners) = self.listeners.get_mut(id) else {
            return;
        };
        let mut event = Event {
            kind,
            target: id.to_owned(),
            current_target: id.to_owned(),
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
    pub fn on(
        &mut self,
        id: impl Into<String>,
        phase: EventPhase,
        f: impl FnMut(&mut Event, &mut T) + 'static,
    ) {
        self.listeners
            .entry(id.into())
            .or_default()
            .push((phase, Box::new(f)));
    }

    /// Deliver capture and bubble events through an immutable snapshot of the index path.
    /// Replacing a node with a missing index aborts delivery.
    pub fn dispatch(&mut self, ui: &mut T, target: usize, kind: EventKind) -> bool {
        if self.listeners.is_empty() {
            return true;
        }
        let Some(element) = ui.event_id(target) else {
            return false;
        };
        let mut event = Event {
            kind,
            target: element.to_owned(),
            current_target: String::new(),
            phase: EventPhase::Capture,
            stopped: false,
            prevented: false,
        };
        let path: Vec<_> = std::iter::successors(Some(target), |&i| ui.parent(i)).collect();
        for phase in [EventPhase::Capture, EventPhase::Bubble] {
            event.phase = phase;
            for offset in 0..path.len() {
                let i = path[if phase == EventPhase::Capture {
                    path.len() - 1 - offset
                } else {
                    offset
                }];
                let Some(e) = ui.event_id(i) else {
                    return false;
                };
                e.clone_into(&mut event.current_target);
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
}

#[cfg(test)]
mod tests {
    use super::*;
    #[derive(Default)]
    struct Tree(Vec<&'static str>);
    impl EventTree for Tree {
        fn event_id(&self, i: usize) -> Option<&str> {
            ["root", "child"].get(i).copied()
        }
        fn parent(&self, i: usize) -> Option<usize> {
            i.checked_sub(1)
        }
    }

    #[test]
    fn routing_preserves_phase_order_and_default_veto() {
        let mut t = Tree::default();
        let mut listeners = Listeners::<Tree>::default();
        listeners.on("", EventPhase::Capture, |_, t| t.0.push("root capture"));
        listeners.on("child", EventPhase::Bubble, |e, t| {
            t.0.push("child bubble");
            e.prevent_default();
        });
        listeners.on("", EventPhase::Bubble, |_, t| t.0.push("root bubble"));
        assert!(!listeners.dispatch(&mut t, 1, EventKind::Click));
        assert_eq!(t.0, ["root capture", "child bubble", "root bubble"]);
        t.0.clear();
        listeners.local(&mut t, 1, EventKind::Mount);
        assert_eq!(t.0, ["child bubble"]);
    }
}
