//! A mounted view owns its listener and effect lifetimes.
use super::Context;
use crate::{
    reactive::{Scope, effect},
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

type Binding = Box<dyn FnMut(&mut Ui) -> bool>;

/// The owner applies pending signal changes before layout. Running effects
/// never need to reborrow the Ui that is currently dispatching an event.
pub struct Component {
    pub ui: Ui,
    pub events: Events,
    pub context: Context<'static>,
    bindings: Vec<Binding>,
    pending: Rc<Cell<bool>>,
}

impl Component {
    pub fn mount(mut ui: Ui, mut events: Events) -> Self {
        events.lifecycle(&mut ui, EventKind::Mount);
        Self {
            ui,
            events,
            context: Context::default(),
            bindings: vec![],
            pending: Rc::default(),
        }
    }
    /// Track all signals read by `read` and retain only the newest value.
    /// The first application happens at the next sync.
    pub fn bind<T: 'static>(
        &mut self,
        mut read: impl FnMut() -> T + 'static,
        mut apply: impl FnMut(&mut Ui, T) + 'static,
    ) {
        let pending = Rc::new(RefCell::new(None));
        let output = pending.clone();
        let dirty = self.pending.clone();
        self.context.scope.keep(effect(move || {
            let next = read();
            output.replace(Some(next));
            dirty.set(true);
        }));
        self.bindings.push(Box::new(move |ui| {
            let value = pending.take();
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
        if !self.pending.replace(false) {
            return false;
        }
        let mut changed = false;
        for apply in &mut self.bindings {
            changed |= apply(&mut self.ui);
        }
        if changed {
            self.events.lifecycle(&mut self.ui, EventKind::Update);
        }
        changed
    }
    pub fn emit(&mut self, id: &str, name: &str, detail: impl Into<String>) -> bool {
        self.events.emit(&mut self.ui, id, name, detail)
    }
}
impl Drop for Component {
    fn drop(&mut self) {
        self.events.cancel(&mut self.ui);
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
