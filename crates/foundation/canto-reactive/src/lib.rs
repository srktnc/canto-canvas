//! Local reactive state. Dependencies are recorded when a signal or memo is read.
//! Hold on to the Effect (or a Scope that owns it) for as long as it should run.
use std::{
    cell::{Cell, RefCell},
    collections::{HashMap, VecDeque},
    rc::{Rc, Weak},
    sync::mpsc,
};

thread_local! {
    static CURRENT: RefCell<Option<Rc<Observer>>> = const { RefCell::new(None) };
    static QUEUE: RefCell<VecDeque<Weak<Observer>>> = const { RefCell::new(VecDeque::new()) };
    static BATCHING: Cell<bool> = const { Cell::new(false) };
}

#[derive(Default)]
struct Source {
    readers: RefCell<HashMap<*const Observer, Weak<Observer>>>,
}

impl Source {
    fn track(self: &Rc<Self>) {
        CURRENT.with_borrow(|active| {
            if let Some(o) = active
                && self
                    .readers
                    .borrow_mut()
                    .insert(Rc::as_ptr(o), Rc::downgrade(o))
                    .is_none()
            {
                o.dependencies.borrow_mut().push(Rc::downgrade(self));
            }
        });
    }

    fn invalidate(&self) {
        // Dirty the *entire* memo graph before running any effects. This also
        // guarantees consistent reads through two paths to the same source.
        for o in self.readers.borrow().values().filter_map(Weak::upgrade) {
            if !o.dirty.replace(true) {
                match &o.kind {
                    Kind::Memo(source) => source.invalidate(),
                    Kind::Effect(_) => QUEUE.with_borrow_mut(|q| q.push_back(Rc::downgrade(&o))),
                }
            }
        }
    }
}

enum Kind {
    Memo(Rc<Source>),
    Effect(RefCell<Box<dyn FnMut()>>),
}
struct Observer {
    runs: Cell<u64>,
    dependencies: RefCell<Vec<Weak<Source>>>,
    dirty: Cell<bool>,
    kind: Kind,
}
impl Observer {
    fn new(kind: Kind) -> Rc<Self> {
        Rc::new(Self {
            dependencies: Default::default(),
            runs: Cell::new(0),
            dirty: Cell::new(true),
            kind,
        })
    }
    fn detach(&self) {
        for source in self
            .dependencies
            .borrow_mut()
            .drain(..)
            .filter_map(|dep| dep.upgrade())
        {
            source
                .readers
                .borrow_mut()
                .remove(&std::ptr::from_ref(self));
        }
    }
    fn run<T>(self: &Rc<Self>, f: impl FnOnce() -> T) -> T {
        self.detach();
        self.dirty.set(false);
        self.runs.set(self.runs.get().saturating_add(1));
        let _restore = Restore(CURRENT.replace(Some(self.clone())));
        f()
    }
}
impl Drop for Observer {
    fn drop(&mut self) {
        self.detach();
    }
}
struct Restore(Option<Rc<Observer>>);
impl Drop for Restore {
    fn drop(&mut self) {
        CURRENT.set(self.0.take());
    }
}

/// Read a snapshot without registering a dependency in the current computation.
pub fn untracked<T>(f: impl FnOnce() -> T) -> T {
    let _restore = Restore(CURRENT.take());
    f()
}

/// Nested writes invalidate memos immediately. Subscribers run at most once
/// per queued change when the outermost batch completes.
pub fn batch<R>(f: impl FnOnce() -> R) -> R {
    if BATCHING.replace(true) {
        return f();
    }
    struct Reset;
    impl Drop for Reset {
        fn drop(&mut self) {
            BATCHING.set(false);
        }
    }
    let _reset = Reset;
    let result = f();
    let mut runs = HashMap::new();
    while let Some(next) = QUEUE.with_borrow_mut(VecDeque::pop_front) {
        let Some(o) = next.upgrade() else { continue };
        let count = runs.entry(Rc::as_ptr(&o)).or_insert(0);
        *count += 1;
        assert!(*count <= 100, "reactive feedback cycle");
        if let Kind::Effect(callback) = &o.kind {
            o.run(|| (callback.borrow_mut())());
        }
    }
    result
}

/// A writable UI-thread signal. Clones share the same value and subscriptions.
pub struct Signal<T> {
    source: Rc<Source>,
    value: Rc<RefCell<T>>,
}
impl<T> Clone for Signal<T> {
    fn clone(&self) -> Self {
        Self {
            source: self.source.clone(),
            value: self.value.clone(),
        }
    }
}
pub fn signal<T>(value: T) -> Signal<T> {
    Signal {
        source: Rc::default(),
        value: Rc::new(RefCell::new(value)),
    }
}
/// A retained text destination for signal bindings.
pub trait TextTarget {
    fn has_target(&self, id: &str) -> bool;
    fn write_text(&mut self, id: &str, value: &str);
}

/// Downstream subscription snapshot. Node IDs are indices local to this snapshot.
/// No signal values, addresses or live subscriptions are retained.
#[derive(Debug)]
pub struct DependencyNode {
    pub kind: &'static str,
    pub dirty: bool,
    pub runs: u64,
    pub readers: Vec<usize>,
}
impl<T> Signal<T> {
    /// Follow active readers, including shared computations, without evaluating them.
    /// Node zero is this signal. Runs count executions, including initial evaluation.
    pub fn dependencies(&self) -> Vec<DependencyNode> {
        let mut nodes = vec![DependencyNode {
            kind: "signal",
            dirty: false,
            runs: 0,
            readers: vec![],
        }];
        let mut queue = VecDeque::from([(0, self.source.clone())]);
        let mut seen = HashMap::new();
        while let Some((id, source)) = queue.pop_front() {
            for reader in source.readers.borrow().values().filter_map(Weak::upgrade) {
                let next = *seen.entry(Rc::as_ptr(&reader)).or_insert_with(|| {
                    let index = nodes.len();
                    let kind = match &reader.kind {
                        Kind::Memo(output) => {
                            queue.push_back((index, output.clone()));
                            "computed"
                        }
                        Kind::Effect(_) => "effect",
                    };
                    nodes.push(DependencyNode {
                        kind,
                        dirty: reader.dirty.get(),
                        runs: reader.runs.get(),
                        readers: vec![],
                    });
                    index
                });
                nodes[id].readers.push(next);
            }
        }
        nodes
    }
    pub fn with<R>(&self, read: impl FnOnce(&T) -> R) -> R {
        self.source.track();
        read(&self.value.borrow())
    }
    pub fn get(&self) -> T
    where
        T: Clone,
    {
        self.with(Clone::clone)
    }
    pub fn set(&self, value: T)
    where
        T: PartialEq,
    {
        if *self.value.borrow() != value {
            self.value.replace(value);
            batch(|| self.source.invalidate());
        }
    }
    pub fn update(&self, change: impl FnOnce(&mut T))
    where
        T: Clone + PartialEq,
    {
        let mut next = self.value.borrow().clone();
        change(&mut next);
        self.set(next);
    }
    /// Bind this value to text on an existing retained view. Dropping the
    /// returned effect detaches the binding.
    pub fn bind_text<V: TextTarget + 'static>(
        &self,
        view: &Rc<RefCell<V>>,
        id: &str,
    ) -> Result<Effect, String>
    where
        T: std::fmt::Display + 'static,
    {
        if !view.borrow().has_target(id) {
            return Err(format!("unknown text target #{id}"));
        }
        let view = Rc::downgrade(view);
        let name = id.to_owned();
        let source = self.clone();
        Ok(effect(move || {
            if let Some(view) = view.upgrade() {
                view.borrow_mut()
                    .write_text(&name, &source.with(ToString::to_string));
            }
        }))
    }
}

/// Lazily recomputed, shared read-only value.
pub struct Computed<T> {
    watch: Rc<Observer>,
    calculate: Rc<dyn Fn() -> T>,
    value: Rc<RefCell<Option<T>>>,
}
pub fn computed<T>(f: impl Fn() -> T + 'static) -> Computed<T> {
    Computed {
        watch: Observer::new(Kind::Memo(Rc::default())),
        calculate: Rc::new(f),
        value: Rc::default(),
    }
}
impl<T> Clone for Computed<T> {
    fn clone(&self) -> Self {
        Self {
            watch: self.watch.clone(),
            calculate: self.calculate.clone(),
            value: self.value.clone(),
        }
    }
}
impl<T> Computed<T> {
    pub fn get(&self) -> T
    where
        T: Clone,
    {
        self.with(Clone::clone)
    }
    /// Borrow a cached value while tracking the reader, even for non-Clone data.
    pub fn with<R>(&self, read: impl FnOnce(&T) -> R) -> R {
        if let Kind::Memo(source) = &self.watch.kind {
            source.track();
        }
        if self.watch.dirty.get() {
            let value = self.watch.run(|| (self.calculate)());
            self.value.replace(Some(value));
        }
        read(
            self.value
                .borrow()
                .as_ref()
                .expect("recursive computed value"),
        )
    }
}

#[must_use = "dropping the effect unsubscribes it"]
pub struct Effect {
    _observer: Rc<Observer>,
}
pub fn effect(f: impl FnMut() + 'static) -> Effect {
    let o = Observer::new(Kind::Effect(RefCell::new(Box::new(f))));
    batch(|| QUEUE.with_borrow_mut(|q| q.push_back(Rc::downgrade(&o))));
    Effect { _observer: o }
}

/// Own subscriptions and teardown callbacks for a component's lifetime.
#[derive(Default)]
pub struct Scope {
    effects: Vec<Effect>,
    cleanup: Vec<Box<dyn FnOnce()>>,
}
impl Scope {
    pub fn keep(&mut self, e: Effect) {
        self.effects.push(e)
    }
    pub fn on_cleanup(&mut self, f: impl FnOnce() + 'static) {
        self.cleanup.push(Box::new(f))
    }
}
impl Drop for Scope {
    fn drop(&mut self) {
        self.effects.clear();
        while let Some(f) = self.cleanup.pop() {
            f()
        }
    }
}

/// Bridge a worker or async task to the UI thread. Send a value then wake the
/// host window. Call drain on the UI thread before the next draw.
pub struct Inbox<T> {
    pub value: Signal<T>,
    rx: mpsc::Receiver<T>,
}
pub fn inbox<T: Send>(initial: T) -> (mpsc::Sender<T>, Inbox<T>) {
    let (tx, rx) = mpsc::channel();
    (
        tx,
        Inbox {
            value: signal(initial),
            rx,
        },
    )
}
impl<T: PartialEq> Inbox<T> {
    pub fn drain(&self) -> bool {
        if let Some(v) = self.rx.try_iter().last() {
            self.value.set(v);
            true
        } else {
            false
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn borrowed_memos_track_batched_changes_without_cloning_data() {
        struct Rows(Vec<usize>);
        let count = signal(2);
        let rows = computed({
            let count = count.clone();
            move || Rows((0..count.get()).collect())
        });
        let lengths = signal(Vec::new());
        let _effect = effect({
            let lengths = lengths.clone();
            let rows = rows.clone();
            move || lengths.update(|v| v.push(rows.with(|r| r.0.len())))
        });
        batch(|| {
            count.set(4);
            count.set(9);
        });
        assert_eq!(lengths.get(), vec![2, 9]);
        assert_eq!(rows.with(|r| r.0[8]), 8);
    }
    #[test]
    fn graph_tracks_shared_readers_without_retaining_subscriptions() {
        let input = signal(1);
        let memo = computed({
            let input = input.clone();
            move || input.get() * 2
        });
        let sub = effect({
            let input = input.clone();
            let memo = memo.clone();
            move || {
                let _ = (memo.get(), input.get());
            }
        });
        batch(|| {
            input.set(2);
            input.set(3);
            input.set(3);
        });
        let nodes = input.dependencies();
        assert_eq!(nodes.len(), 3);
        let effect = nodes.iter().position(|n| n.kind == "effect").unwrap();
        let computed = nodes.iter().find(|n| n.kind == "computed").unwrap();
        assert_eq!(computed.readers, vec![effect]);
        assert_eq!(nodes[effect].runs, 2);
        assert_eq!(computed.runs, 2);
        drop(sub);
        input.set(4);
        assert!(input.dependencies()[1].dirty);
        drop(memo);
        assert_eq!(input.dependencies().len(), 1);
    }
    #[test]
    fn diamond_is_consistent_and_computation_is_lazy() {
        let x = signal(2);
        let seen = signal(vec![]);
        let y = computed({
            let x = x.clone();
            move || x.get() * 2
        });
        let z = computed({
            let x = x.clone();
            let y = y.clone();
            move || x.get() + y.get()
        });
        let _sub = effect({
            let z = z.clone();
            let seen = seen.clone();
            move || seen.update(|log| log.push(z.get()))
        });
        batch(|| {
            x.set(3);
            assert_eq!(y.get(), 6);
            batch(|| x.set(4));
            x.set(4)
        });
        x.set(4);
        assert_eq!(seen.get(), vec![6, 12]);
    }
    #[test]
    fn switches_dependencies_and_disposes() {
        let a = signal(0);
        let b = signal(1);
        let left = signal(true);
        let events = signal(vec![]);
        let mut scope = Scope::default();
        scope.keep(effect({
            let (a, b, left, events) = (a.clone(), b.clone(), left.clone(), events.clone());
            move || {
                let n = if left.get() { a.get() } else { b.get() };
                events.update(|log| log.push(n))
            }
        }));
        scope.on_cleanup({
            let events = events.clone();
            move || events.update(|log| log.push(-1))
        });
        b.set(2);
        left.set(false);
        a.set(3);
        batch(|| {
            b.set(4);
            drop(scope);
        });
        assert_eq!(events.get(), vec![0, 2, -1]);
        assert!(b.source.readers.borrow().is_empty());
    }
}
