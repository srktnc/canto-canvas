//! Local application state. The host owns navigation, plugin lifetimes and
//! background work. No global registry, executor or window is required.
use canto_core::reactive::{Effect, Scope, Signal, effect, signal};
use serde::{Serialize, de::DeserializeOwned};
use std::{
    any::{Any, TypeId},
    collections::{BTreeMap, HashMap, VecDeque},
    fs,
    io::{self, Write},
    path::Path,
    sync::mpsc,
};
use std::{collections::HashSet, hash::Hash};
use unicode_segmentation::UnicodeSegmentation;

/// Bounded snapshot history. A new edit after undo discards the redo branch.
pub struct History<T> {
    past: VecDeque<T>,
    current: T,
    future: Vec<T>,
    limit: usize,
}
impl<T> History<T> {
    pub fn new(initial: T, limit: usize) -> Self {
        Self {
            past: VecDeque::new(),
            current: initial,
            future: vec![],
            limit,
        }
    }
    pub fn current(&self) -> &T {
        &self.current
    }
    pub fn push(&mut self, next: T) -> bool
    where
        T: PartialEq,
    {
        if self.current == next {
            return false;
        }
        self.future.clear();
        self.past
            .push_back(std::mem::replace(&mut self.current, next));
        if self.past.len() > self.limit {
            self.past.pop_front();
        }
        true
    }
    pub fn undo(&mut self) -> bool {
        let Some(previous) = self.past.pop_back() else {
            return false;
        };
        self.future
            .push(std::mem::replace(&mut self.current, previous));
        true
    }
    pub fn redo(&mut self) -> bool {
        let Some(next) = self.future.pop() else {
            return false;
        };
        self.past
            .push_back(std::mem::replace(&mut self.current, next));
        true
    }
}

/// A matched page plus all the registered layouts along its route.
#[derive(Debug, PartialEq)]
pub struct Route<R> {
    pub path: String,
    pub layouts: Vec<R>,
    pub page: R,
    pub params: BTreeMap<String, String>,
}

/// Absolute paths. A segment starting with a colon captures one value.
/// Register more specific routes first when two patterns match the same path.
pub struct Router<R> {
    patterns: Vec<(String, R)>,
    history: History<Route<R>>,
}
fn segments(path: &str) -> Result<Vec<&str>, String> {
    if path == "/" {
        return Ok(vec![]);
    }
    let Some(tail) = path.strip_prefix('/') else {
        return Err(format!("expected absolute path: {path}"));
    };
    let parts: Vec<_> = tail.split('/').collect();
    if path.contains(['?', '#']) || parts.iter().any(|p| matches!(*p, "" | "." | ".." | ":")) {
        return Err(format!("invalid route: {path}"));
    }
    Ok(parts)
}
impl<R: Clone + PartialEq> Router<R> {
    pub fn new<'a>(
        routes: impl IntoIterator<Item = (&'a str, R)>,
        initial: &str,
    ) -> Result<Self, String> {
        let mut patterns = vec![];
        for (pattern, page) in routes {
            let mut names = std::collections::HashSet::new();
            for name in segments(pattern)?
                .iter()
                .filter_map(|s| s.strip_prefix(':'))
            {
                if !names.insert(name) {
                    return Err(format!("duplicate parameter {name}"));
                }
            }
            if patterns.iter().any(|(p, _)| p == pattern) {
                return Err(format!("duplicate route {pattern}"));
            }
            patterns.push((pattern.to_owned(), page));
        }
        let first = Self::resolve(&patterns, initial)?;
        Ok(Self {
            patterns,
            history: History::new(first, 100),
        })
    }
    fn resolve(patterns: &[(String, R)], path: &str) -> Result<Route<R>, String> {
        let parts = segments(path)?;
        for (pattern, page) in patterns {
            let keys = segments(pattern)?;
            if keys.len() != parts.len()
                || !keys
                    .iter()
                    .zip(&parts)
                    .all(|(key, value)| key.starts_with(':') || key == value)
            {
                continue;
            }
            let params = keys
                .iter()
                .zip(&parts)
                .filter_map(|(key, value)| {
                    key.strip_prefix(':')
                        .map(|k| (k.to_owned(), (*value).to_owned()))
                })
                .collect();
            // Match ancestors against the chosen pattern so a dynamic layout
            // cannot capture a sibling's static page.
            let mut layouts = vec![];
            for (index, _) in pattern.match_indices('/') {
                let parent = if index == 0 { "/" } else { &pattern[..index] };
                if parent != pattern
                    && let Some((_, layout)) = patterns.iter().find(|(p, _)| p == parent)
                {
                    layouts.push(layout.clone());
                }
            }
            return Ok(Route {
                path: path.to_owned(),
                layouts,
                page: page.clone(),
                params,
            });
        }
        Err(format!("unknown route {path}"))
    }
    pub fn current(&self) -> &Route<R> {
        self.history.current()
    }
    pub fn navigate(&mut self, path: &str) -> Result<bool, String> {
        Ok(self.history.push(Self::resolve(&self.patterns, path)?))
    }
    pub fn back(&mut self) -> bool {
        self.history.undo()
    }
    pub fn forward(&mut self) -> bool {
        self.history.redo()
    }
}

/// Component lifetime and typed services. Children can shadow services and
/// borrow their parent, so a parent's teardown cannot run before its children.
#[derive(Default)]
pub struct Context<'a> {
    pub scope: Scope,
    services: HashMap<TypeId, Box<dyn Any>>,
    parent: Option<&'a Context<'a>>,
}
impl Context<'_> {
    pub fn child(&self) -> Context<'_> {
        Context {
            parent: Some(self),
            ..Default::default()
        }
    }
    pub fn provide<T: 'static>(&mut self, value: T) {
        self.services.insert(TypeId::of::<T>(), Box::new(value));
    }
    pub fn get<T: 'static>(&self) -> Option<&T> {
        self.services
            .get(&TypeId::of::<T>())
            .and_then(|v| v.downcast_ref())
            .or_else(|| self.parent?.get())
    }
    /// Install a plugin once in this context. Register effects and teardown
    /// callbacks on its scope, which is dropped before the provided services.
    pub fn install(&mut self, plugin: impl FnOnce(&mut Self)) {
        plugin(self);
    }
}

#[derive(Clone, Debug, PartialEq)]
pub enum ResourceState<T, E> {
    Idle,
    Loading,
    Ready(T),
    Failed(E),
}
impl<T, E> ResourceState<T, E> {
    /// Select only the active view, including a placeholder while waiting
    /// and a local fallback on failure.
    pub fn render<V>(
        &self,
        placeholder: impl FnOnce() -> V,
        ready: impl FnOnce(&T) -> V,
        fallback: impl FnOnce(&E) -> V,
    ) -> V {
        match self {
            Self::Idle | Self::Loading => placeholder(),
            Self::Ready(value) => ready(value),
            Self::Failed(error) => fallback(error),
        }
    }
}

/// A one-shot reply. Move it into a worker or future. A stale or cancelled
/// request returns false and never replaces a newer result.
pub struct Reply<T, E>(mpsc::Sender<Result<T, E>>);
impl<T, E> Reply<T, E> {
    pub fn finish(self, result: Result<T, E>) -> bool {
        self.0.send(result).is_ok()
    }
}

/// Lazily requested data. Poll on the host thread after a worker wakes it.
pub struct Resource<T, E = String> {
    state: Signal<ResourceState<T, E>>,
    pending: Option<mpsc::Receiver<Result<T, E>>>,
}
impl<T, E> Default for Resource<T, E> {
    fn default() -> Self {
        Self {
            state: signal(ResourceState::Idle),
            pending: None,
        }
    }
}
impl<T: PartialEq, E: PartialEq> Resource<T, E> {
    pub fn with<V>(&self, read: impl FnOnce(&ResourceState<T, E>) -> V) -> V {
        self.state.with(read)
    }
    /// Subscribe without borrowing the resource while its owner polls it.
    pub fn subscribe(&self, mut read: impl FnMut(&ResourceState<T, E>) + 'static) -> Effect
    where
        T: 'static,
        E: 'static,
    {
        let state = self.state.clone();
        effect(move || state.with(&mut read))
    }
    pub fn start(&mut self) -> Reply<T, E> {
        let (send, receive) = mpsc::channel();
        self.pending = Some(receive);
        self.state.set(ResourceState::Loading);
        Reply(send)
    }
    pub fn cancel(&mut self) -> bool {
        if self.pending.take().is_none() {
            return false;
        }
        self.state.set(ResourceState::Idle);
        true
    }
    pub fn poll(&mut self) -> bool {
        let Some(receiver) = &self.pending else {
            return false;
        };
        let next = match receiver.try_recv() {
            Ok(Ok(value)) => ResourceState::Ready(value),
            Ok(Err(error)) => ResourceState::Failed(error),
            Err(mpsc::TryRecvError::Empty) => return false,
            Err(mpsc::TryRecvError::Disconnected) => ResourceState::Idle,
        };
        self.pending = None;
        self.state.set(next);
        true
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
    /// Return the existing cleanup scope or append one row with its default value.
    pub fn scope_or_default(&mut self, key: K) -> &mut Scope
    where
        T: Default,
    {
        let entry = self.rows.entry(key);
        if let std::collections::hash_map::Entry::Vacant(v) = &entry {
            self.order.push(v.key().clone());
        }
        &mut entry.or_default().0
    }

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

/// Run rules in order, returning the first failing diagnostic. Empty optional
/// fields bypass constraints unless Required is present.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Rule {
    Required,
    Length { min: usize, max: usize },
    Range { min: f64, max: f64 },
    Email,
}
pub fn validate(value: &str, rules: &[Rule]) -> Result<(), String> {
    let s = value.trim();
    if s.is_empty() {
        return if rules.contains(&Rule::Required) {
            Err("Enter a value.".into())
        } else {
            Ok(())
        };
    }
    for rule in rules {
        match *rule {
            Rule::Required => (),
            Rule::Length { min, max } => {
                if !(min..=max).contains(&s.graphemes(true).count()) {
                    return Err(format!("Use {min} to {max} characters."));
                }
            }
            Rule::Range { min, max } => {
                if !s
                    .parse::<f64>()
                    .is_ok_and(|n| n.is_finite() && (min..=max).contains(&n))
                {
                    return Err(format!("Enter a number from {min} to {max}."));
                }
            }
            Rule::Email => {
                let valid = s.split_once('@').is_some_and(|(user, domain)| {
                    !user.is_empty()
                        && !domain.contains('@')
                        && domain.contains('.')
                        && domain.split('.').all(|p| !p.is_empty())
                });
                if !valid || s.chars().any(char::is_whitespace) {
                    return Err("Enter an email address.".into());
                }
            }
        }
    }
    Ok(())
}

/// Return every invalid field, keyed by its control ID.
pub fn validate_form<'a>(
    fields: impl IntoIterator<Item = (&'a str, &'a str, &'a [Rule])>,
) -> BTreeMap<&'a str, String> {
    fields
        .into_iter()
        .filter_map(|(id, value, rules)| validate(value, rules).err().map(|error| (id, error)))
        .collect()
}

/// Lookup order is exact locale, primary language, default locale, key.
#[derive(Default)]
pub struct Messages {
    fallback: String,
    locales: HashMap<String, HashMap<String, String>>,
}
impl Messages {
    pub fn new(fallback: &str) -> Self {
        Self {
            fallback: fallback.into(),
            ..Default::default()
        }
    }
    pub fn add<'a>(
        &mut self,
        locale: &str,
        messages: impl IntoIterator<Item = (&'a str, &'a str)>,
    ) {
        self.locales
            .entry(locale.into())
            .or_default()
            .extend(messages.into_iter().map(|(k, v)| (k.into(), v.into())));
    }
    pub fn text<'a>(&'a self, locale: &str, key: &'a str) -> &'a str {
        [
            Some(locale),
            locale.split_once('-').map(|(lang, _)| lang),
            Some(self.fallback.as_str()),
        ]
        .into_iter()
        .flatten()
        .find_map(|lang| self.locales.get(lang)?.get(key).map(String::as_str))
        .unwrap_or(key)
    }
}

/// Only a missing file uses defaults. Corrupt settings remain diagnosable.
pub fn load_settings<T: DeserializeOwned + Default>(path: impl AsRef<Path>) -> io::Result<T> {
    match fs::read(path) {
        Ok(bytes) => serde_json::from_slice(&bytes)
            .map_err(|e| io::Error::new(io::ErrorKind::InvalidData, e)),
        Err(e) if e.kind() == io::ErrorKind::NotFound => Ok(T::default()),
        Err(e) => Err(e),
    }
}

/// Stage a complete JSON document beside the destination before replacing it.
/// The parent directory must already exist.
pub fn save_settings(path: impl AsRef<Path>, settings: &impl Serialize) -> io::Result<()> {
    let path = path.as_ref();
    let json = serde_json::to_vec_pretty(settings)?;
    let mut name = path.as_os_str().to_owned();
    name.push(format!(".{}.tmp", std::process::id()));
    let tmp = Path::new(&name);
    let mut file = fs::File::create_new(tmp)?;
    let result = file.write_all(&json).and_then(|()| file.sync_all());
    drop(file);
    let result = result.and_then(|()| fs::rename(tmp, path));
    if result.is_err() {
        let _ = fs::remove_file(tmp);
    }
    result
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::{cell::RefCell, rc::Rc};

    #[test]
    fn navigation_and_edits_share_bounded_branching_history() {
        let mut router = Router::new(
            [
                ("/", "root"),
                ("/work", "list"),
                ("/work/:id", "detail"),
                ("/work/:id/edit", "editor"),
            ],
            "/",
        )
        .unwrap();
        assert!(router.navigate("/work/17/edit").unwrap());
        assert_eq!(router.current().params["id"], "17");
        assert_eq!(router.current().layouts, ["root", "list", "detail"]);
        assert!(router.navigate("/work/17/unknown").is_err());
        assert_eq!(router.current().page, "editor");
        assert!(router.back());
        assert!(router.forward());
        assert!(router.back());
        assert!(router.navigate("/work").unwrap());
        assert!(!router.forward());
        assert!(Router::new([("/:x/:x", ())], "/a/b").is_err());
        let mut edits = History::new(1, 1);
        edits.push(2);
        edits.push(3);
        assert!(edits.undo());
        assert!(!edits.undo());
        assert_eq!(*edits.current(), 2);
    }

    #[test]
    fn scoped_plugin_inherits_services_then_unmounts() {
        let active = signal(false);
        let mut root = Context::default();
        root.provide(1u32);
        {
            let mut child = root.child();
            child.install(|cx| {
                assert_eq!(cx.get::<u32>(), Some(&1));
                cx.provide(2u32);
                let flag = active.clone();
                flag.set(true);
                cx.scope.on_cleanup(move || flag.set(false));
            });
            assert_eq!(child.get::<u32>(), Some(&2));
            assert!(active.get());
        }
        assert!(!active.get());
        assert_eq!(root.get::<u32>(), Some(&1));
    }

    #[test]
    fn resources_discard_stale_results_and_render_only_active_branch() {
        let mut data = Resource::<i32, &'static str>::default();
        let seen = signal(vec![]);
        let log = seen.clone();
        let _subscription = data.subscribe(move |state| log.update(|v| v.push(state.clone())));
        let stale = data.start();
        let current = data.start();
        assert!(!stale.finish(Ok(3)));
        assert!(!data.poll());
        assert!(
            std::thread::spawn(move || current.finish(Err("offline")))
                .join()
                .unwrap()
        );
        assert!(data.poll());
        assert_eq!(
            data.with(|s| s.render(|| panic!(), |_| panic!(), |e| *e)),
            "offline"
        );
        assert_eq!(
            seen.get(),
            [
                ResourceState::Idle,
                ResourceState::Loading,
                ResourceState::Failed("offline")
            ]
        );
        assert!(data.start().finish(Ok(7)));
        assert!(data.poll());
        assert_eq!(data.with(|s| s.render(|| 0, |v| *v, |_| -1)), 7);
        drop(data.start());
        assert!(data.poll());
        assert_eq!(data.with(Clone::clone), ResourceState::Idle);
        let pending = data.start();
        assert!(data.cancel());
        assert!(!pending.finish(Ok(1)));
    }

    #[test]
    fn settings_roundtrip_and_corruption_is_visible() {
        let path = std::env::temp_dir().join(format!("canto-settings-{}.json", std::process::id()));
        assert_eq!(load_settings::<u32>(&path).unwrap(), 0);
        save_settings(&path, &20).unwrap();
        save_settings(&path, &42).unwrap();
        assert_eq!(load_settings::<u32>(&path).unwrap(), 42);
        fs::write(&path, "{").unwrap();
        assert_eq!(
            load_settings::<u32>(&path).unwrap_err().kind(),
            io::ErrorKind::InvalidData
        );
        fs::remove_file(path).unwrap();
    }

    #[test]
    fn messages_and_form_errors() {
        let mut messages = Messages::new("en");
        messages.add("en", [("name", "Name"), ("email", "Email")]);
        messages.add("fr", [("name", "Nom")]);
        assert_eq!(messages.text("fr-CA", "name"), "Nom");
        assert_eq!(messages.text("fr", "email"), "Email");
        assert_eq!(messages.text("fr", "help"), "help");
        let errors = validate_form([
            ("name", "", &[Rule::Required][..]),
            ("email", "invalid", &[Rule::Email]),
            ("city", "Lyon", &[Rule::Required]),
        ]);
        assert_eq!(
            errors.keys().copied().collect::<Vec<_>>(),
            ["email", "name"]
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
