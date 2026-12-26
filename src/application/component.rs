//! A mounted view owns its listener and effect lifetimes.
use super::Context;
use crate::{
    reactive::{Scope, effect, untracked},
    ui::{
        Ui,
        events::{EventKind, Events},
    },
};
use std::{
    cell::{Cell, RefCell},
    collections::{HashMap, HashSet},
    hash::Hash,
    rc::Rc,
};

type Render = Box<dyn FnMut(&Ui) -> Option<Result<Ui, String>>>;
type Binding = Box<dyn FnMut(&mut Ui, bool) -> bool>;

/// The owner applies pending signal changes before layout. Running effects
/// never need to reborrow the Ui that is currently dispatching an event.
pub struct Component {
    pub ui: Ui,
    pub events: Events,
    nodes: KeyedList<String, ()>,
    pub context: Context<'static>,
    bindings: Vec<Binding>,
    render: Option<Render>,
    pending: Rc<Cell<bool>>,
}

impl Component {
    pub fn mount(mut ui: Ui, mut events: Events) -> Self {
        events.lifecycle(&mut ui, EventKind::Mount);
        events.child_lifecycle(&mut ui, None, EventKind::Mount);
        Self {
            ui,
            events,
            context: Context::default(),
            bindings: vec![],
            render: None,
            nodes: KeyedList::default(),
            pending: Rc::default(),
        }
    }
    /// Mount a generated XML view and track the signals read by `read`.
    /// Later writes only queue props. The renderer runs once at the next sync.
    pub fn reactive<T: 'static>(
        mut read: impl FnMut() -> T + 'static,
        mut render: impl FnMut(&T, Option<&Ui>) -> Result<Ui, String> + 'static,
        events: Events,
    ) -> Result<Self, String> {
        let props = Rc::new(RefCell::new(None));
        let pending = Rc::new(Cell::new(false));
        let output = props.clone();
        let dirty = pending.clone();
        let watch = effect(move || {
            output.replace(Some(read()));
            dirty.set(true);
        });
        let initial = props
            .take()
            .ok_or("mount a reactive view outside a signal batch")?;
        pending.set(false);
        let mut view = Self::mount(render(&initial, None)?, events);
        view.pending = pending;
        view.context.scope.keep(watch);
        view.render = Some(Box::new(move |old| {
            props.take().map(|next| render(&next, Some(old)))
        }));
        Ok(view)
    }
    /// Attach effects or cleanup to a currently mounted named element.
    /// Its scope survives moves and is dropped when the element disappears.
    pub fn node_scope(&mut self, id: &str) -> Option<&mut Scope> {
        self.ui.get(id)?;
        if !self.nodes.rows.contains_key(id) {
            self.nodes.order.push(id.to_string());
        }
        Some(&mut self.nodes.rows.entry(id.to_string()).or_default().0)
    }

    /// Track all signals read by `read` and retain only the newest value.
    /// The first application happens at the next sync.
    pub fn bind<T: 'static>(
        &mut self,
        read: impl FnMut() -> T + 'static,
        mut apply: impl FnMut(&mut Ui, T) + 'static,
    ) {
        let pending = Rc::new(RefCell::new(None));
        let output = pending.clone();
        let dirty = self.pending.clone();
        let read = Rc::new(RefCell::new(read));
        let tracked = read.clone();
        self.context.scope.keep(effect(move || {
            let next = tracked.borrow_mut()();
            output.replace(Some(next));
            dirty.set(true);
        }));
        self.bindings.push(Box::new(move |ui, replaced| {
            // A new tree also needs current values from unchanged bindings.
            let value = pending
                .take()
                .or_else(|| replaced.then(|| untracked(&mut *read.borrow_mut())));
            if let Some(value) = value {
                apply(ui, value);
                true
            } else {
                false
            }
        }));
    }
    pub fn bind_text<T: ToString + 'static>(
        &mut self,
        id: &str,
        read: impl FnMut() -> T + 'static,
    ) -> Result<(), String> {
        if self.ui.get(id).is_none() {
            return Err(format!("unknown text target #{id}"));
        }
        let id = id.to_owned();
        self.bind(read, move |ui, value| {
            ui.set_text(&id, &value.to_string());
        });
        Ok(())
    }
    pub fn pending(&self) -> bool {
        self.pending.get()
    }
    /// Flush once per frame. A change made by an update listener is pending
    /// for the next pass, preventing recursive render loops.
    pub fn sync(&mut self) -> bool {
        self.try_sync().unwrap_or_else(|error| {
            eprintln!("component update: {error}");
            false
        })
    }

    /// Failed renders leave the last valid tree and its scopes mounted.
    pub fn try_sync(&mut self) -> Result<bool, String> {
        if !self.pending.replace(false) {
            return Ok(false);
        }
        let mut changed = false;
        if let Some(render) = self.render.as_mut()
            && let Some(next) = render(&self.ui)
        {
            let replacement = next.and_then(|mut next| {
                next.validate_replacement(&self.ui)?;
                Ok(next)
            });
            let mut next = match replacement {
                Ok(next) => next,
                Err(error) => {
                    // Do not lose independent bindings queued in the same batch.
                    if !self.bindings.is_empty() {
                        self.pending.set(true);
                    }
                    return Err(error);
                }
            };
            self.events.before_replace(&mut self.ui, &mut next);
            let old = std::mem::replace(&mut self.ui, next);
            let retained = self
                .nodes
                .order
                .iter()
                .filter(|id| old.same_node(&self.ui, id))
                .cloned()
                .collect::<Vec<_>>();
            self.nodes
                .reconcile(retained, |_, _| ())
                .expect("unique element IDs");
            self.events
                .child_lifecycle(&mut self.ui, Some(&old), EventKind::Mount);
            changed = true;
        }
        let replaced = changed;
        for apply in &mut self.bindings {
            changed |= apply(&mut self.ui, replaced);
        }
        if changed {
            self.events.lifecycle(&mut self.ui, EventKind::Update);
        }
        Ok(changed)
    }
    pub fn emit(&mut self, id: &str, name: &str, detail: impl Into<String>) -> bool {
        self.events.emit(&mut self.ui, id, name, detail)
    }
}
impl Drop for Component {
    fn drop(&mut self) {
        self.events.cancel(&mut self.ui);
        self.events
            .child_lifecycle(&mut self.ui, None, EventKind::Unmount);
        self.events.lifecycle(&mut self.ui, EventKind::Unmount);
    }
}

/// Reconcile state by stable user key. Row scopes own subscriptions and
/// cleanup even when rows move. Duplicate keys reject the whole update.
pub struct KeyedList<K, T> {
    order: Vec<K>,
    rows: HashMap<K, (Scope, T)>,
}
impl<K, T> Default for KeyedList<K, T> {
    fn default() -> Self {
        Self {
            order: Vec::new(),
            rows: HashMap::new(),
        }
    }
}
impl<K: Eq + Hash + Clone, T> KeyedList<K, T> {
    /// Mount only new keys, then drop removed rows. Returns the conflicting
    /// key without mounting or unmounting anything on invalid input.
    pub fn reconcile(
        &mut self,
        keys: impl IntoIterator<Item = K>,
        mut mount: impl FnMut(&K, &mut Scope) -> T,
    ) -> Result<(), K> {
        let order: Vec<K> = keys.into_iter().collect();
        let mut unique = HashSet::with_capacity(order.len());
        for k in &order {
            if !unique.insert(k) {
                return Err(k.clone());
            }
        }
        for k in &order {
            self.rows.entry(k.clone()).or_insert_with(|| {
                let mut scope = Scope::default();
                let row = mount(k, &mut scope);
                (scope, row)
            });
        }
        self.rows.retain(|k, _| unique.contains(k));
        self.order = order;
        Ok(())
    }
    pub fn iter(&self) -> impl ExactSizeIterator<Item = (&K, &T)> {
        self.order.iter().map(|k| (k, &self.rows[k].1))
    }
    pub fn get_mut(&mut self, key: &K) -> Option<&mut T> {
        self.rows.get_mut(key).map(|(_, row)| row)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{reactive::signal, ui::events::EventPhase};

    #[test]
    fn events_can_write_signals_and_unmount_disposes_effects() {
        let ui = Ui::parse("<Window><Text id='out'/></Window>", "").unwrap();
        let log = Rc::new(RefCell::new(Vec::new()));
        let number = signal(0);
        let mut events = Events::default();
        let trace = log.clone();
        let writer = number.clone();
        events.on("", EventPhase::Bubble, move |e, _| match e.kind {
            EventKind::Mount => trace.borrow_mut().push("mount"),
            EventKind::Custom(..) => writer.update(|v| *v += 1),
            EventKind::Update => trace.borrow_mut().push("update"),
            EventKind::Unmount => trace.borrow_mut().push("unmount"),
            _ => (),
        });
        let mut component = Component::mount(ui, events);
        let reader = number.clone();
        let trace = log.clone();
        component
            .bind_text("out", move || {
                trace.borrow_mut().push("read");
                reader.get()
            })
            .unwrap();
        component.emit("out", "increment", "");
        component.emit("out", "increment", "");
        assert!(component.sync());
        assert_eq!(component.ui.get("out").unwrap().text, "2");
        assert!(!component.sync());
        drop(component);
        number.set(9);
        assert_eq!(
            *log.borrow(),
            ["mount", "read", "read", "read", "update", "unmount"]
        );
    }

    #[test]
    fn reconciliation_preserves_state_and_cleans_up_once() {
        let drops = Rc::new(RefCell::new(Vec::new()));
        let mut rows = KeyedList::default();
        rows.reconcile([1, 2, 3], |&id, scope| {
            let trace = drops.clone();
            scope.on_cleanup(move || trace.borrow_mut().push(id));
            id
        })
        .unwrap();
        *rows.get_mut(&2).unwrap() = 8;
        assert_eq!(rows.reconcile([4, 4], |_, _| panic!()), Err(4));
        assert!(drops.borrow().is_empty());
        rows.reconcile([2, 1], |_, _| panic!()).unwrap();
        assert_eq!(rows.iter().map(|(_, v)| *v).collect::<Vec<_>>(), [8, 1]);
        assert_eq!(*drops.borrow(), [3]);
        drop(rows);
        assert_eq!(drops.borrow().len(), 3);
    }
}
