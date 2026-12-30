//! Command search without window, editor or GPU dependencies.
#[derive(Clone, Copy, Debug)]
pub enum Navigation {
    ArrowDown,
    ArrowUp,
    PageDown,
    PageUp,
    Home,
    End,
}
pub struct Commands {
    names: Vec<String>,
    folded: Vec<String>,
    matches: Vec<usize>,
    query: String,
    selected: usize,
    page: usize,
}
impl Commands {
    pub fn new(names: &[&str]) -> Self {
        Self {
            names: names.iter().map(|s| s.to_string()).collect(),
            folded: names.iter().map(|s| s.to_lowercase()).collect(),
            matches: (0..names.len()).collect(),
            query: String::new(),
            selected: 0,
            page: 1,
        }
    }
    /// Case-insensitive token search. Rank prefixes before substrings, then
    /// token matches in any order. Original command IDs never change.
    pub fn filter(&mut self, query: &str) {
        if self.query == query {
            return;
        }
        query.clone_into(&mut self.query);
        let search = query.trim().to_lowercase();
        self.matches.clear();
        for (i, name) in self.folded.iter().enumerate() {
            if search.split_whitespace().all(|word| name.contains(word)) {
                self.matches.push(i)
            }
        }
        if !search.is_empty() {
            self.matches.sort_by_key(|&i| {
                let name = &self.folded[i];
                if name == &search {
                    0
                } else if name.starts_with(&search) {
                    1
                } else if name.contains(&search) {
                    2
                } else {
                    3
                }
            });
        }
        self.selected = 0;
    }
    pub fn current(&self) -> Option<usize> {
        self.matches.get(self.selected).copied()
    }
    pub fn navigate(&mut self, key: Navigation) -> bool {
        let last = self.matches.len().saturating_sub(1);
        self.selected = match key {
            Navigation::ArrowDown => {
                if self.selected >= last {
                    0
                } else {
                    self.selected + 1
                }
            }
            Navigation::ArrowUp => self.selected.checked_sub(1).unwrap_or(last),
            Navigation::PageDown => (self.selected + self.page).min(last),
            Navigation::PageUp => self.selected.saturating_sub(self.page),
            Navigation::Home => 0,
            Navigation::End => last,
        };
        true
    }

    pub fn len(&self) -> usize {
        self.names.len()
    }
    pub fn is_empty(&self) -> bool {
        self.names.is_empty()
    }
    pub fn set_page(&mut self, size: usize) {
        self.page = size.max(1);
    }
    pub fn page(&self) -> impl Iterator<Item = (usize, &str, bool)> {
        let start = self.selected.saturating_sub(self.page - 1);
        self.matches
            .iter()
            .skip(start)
            .take(self.page)
            .enumerate()
            .map(move |(line, &id)| (id, self.names[id].as_str(), self.selected == start + line))
    }
    pub fn select(&mut self, id: usize) -> bool {
        let Some(i) = self.matches.iter().position(|&x| x == id) else {
            return false;
        };
        self.selected = i;
        true
    }
}
#[test]
fn ranked_search_preserves_indices_and_wraps() {
    let mut c = Commands::new(&["Open image", "Image", "Image settings", "Aç dosya"]);
    c.filter("IMAGE");
    assert_eq!(c.current(), Some(1));
    c.navigate(Navigation::ArrowUp);
    assert_eq!(c.current(), Some(0));
    c.filter("dos aç");
    assert_eq!(c.current(), Some(3));
    c.filter("absent");
    c.navigate(Navigation::End);
    assert_eq!(c.current(), None);
}

/// Host-dispatched shortcuts. The caller supplies scopes from most specific
/// to least specific. The empty scope is application-wide.
#[derive(Default)]
pub struct Shortcuts {
    by_scope: std::collections::BTreeMap<String, std::collections::BTreeMap<String, String>>,
}
fn chord(keys: &str) -> Option<String> {
    let mut parts = keys
        .split('+')
        .map(|s| s.trim().to_ascii_lowercase())
        .collect::<Vec<_>>();
    let key = parts.pop()?;
    if key.is_empty()
        || matches!(key.as_str(), "ctrl" | "alt" | "shift" | "meta")
        || !parts
            .iter()
            .all(|p| matches!(p.as_str(), "ctrl" | "alt" | "shift" | "meta"))
    {
        return None;
    }
    parts.sort_unstable();
    if parts.windows(2).any(|p| p[0] == p[1]) {
        return None;
    }
    parts.push(key);
    Some(parts.join("+"))
}
impl Shortcuts {
    pub fn register(&mut self, scope: &str, keys: &str, command: &str) -> Result<(), String> {
        let k = chord(keys).ok_or("invalid shortcut")?;
        if command.trim().is_empty() {
            return Err("empty command".into());
        }
        let map = self.by_scope.entry(scope.into()).or_default();
        if let Some(existing) = map.get(&k) {
            return Err(format!("{k} already bound to {existing}"));
        }
        map.insert(k, command.into());
        Ok(())
    }
    pub fn resolve(&self, scopes: &[&str], keys: &str) -> Option<&str> {
        let k = chord(keys)?;
        scopes
            .iter()
            .copied()
            .chain([""])
            .find_map(|scope| self.by_scope.get(scope)?.get(&k).map(String::as_str))
    }
    pub fn remove_scope(&mut self, name: &str) -> bool {
        self.by_scope.remove(name).is_some()
    }
}
#[test]
fn scope_fallback_and_conflict() {
    let mut s = Shortcuts::default();
    s.register("", "Shift+Ctrl+S", "save").unwrap();
    s.register("editor", "Ctrl+Shift+S", "save_as").unwrap();
    assert!(s.register("editor", "Shift+CTRL+s", "oops").is_err());
    assert_eq!(s.resolve(&["editor"], "shift+ctrl+s"), Some("save_as"));
    assert!(s.remove_scope("editor"));
    assert_eq!(s.resolve(&["editor"], "shift+ctrl+s"), Some("save"));
}
