//! Search, keyboard selection and bounded popup drawing for a stable command list.
use super::*;
use crate::editor::Editor;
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
    pub fn navigate(&mut self, key: NamedKey) -> bool {
        let last = self.matches.len().saturating_sub(1);
        self.selected = match key {
            NamedKey::ArrowDown => {
                if self.selected >= last {
                    0
                } else {
                    self.selected + 1
                }
            }
            NamedKey::ArrowUp => self.selected.checked_sub(1).unwrap_or(last),
            NamedKey::PageDown => (self.selected + self.page).min(last),
            NamedKey::PageUp => self.selected.saturating_sub(self.page),
            NamedKey::Home => 0,
            NamedKey::End => last,
            _ => return false,
        };
        true
    }
    pub fn palette(
        &mut self,
        p: &mut Panel<'_>,
        id: u64,
        r: Rect,
        query: &mut Editor,
    ) -> Option<usize> {
        p.modal(r);
        p.text_input(Rect::new(r.x + 14., r.y + 14., r.w - 28., 40.), query);
        self.filter(query.document.text());
        self.rows(p, id, Rect::new(r.x + 14., r.y + 64., r.w - 28., r.h - 72.))
    }
    pub fn context(&mut self, p: &mut Panel<'_>, id: u64, anchor: (f32, f32)) -> Option<usize> {
        self.filter("");
        let w = p.area.w.min(240.);
        let h = p.area.h.min(self.names.len() as f32 * 40. + 8.);
        let x = anchor.0.min(p.area.x + p.area.w - w).max(p.area.x);
        let y = anchor.1.min(p.area.y + p.area.h - h).max(p.area.y);
        p.state.hits.clear();
        let r = Rect::new(x, y, w, h);
        p.fill(r, 9., p.theme.panel);
        self.rows(p, id, r.inset(4.))
    }
    fn rows(&mut self, p: &mut Panel<'_>, id: u64, r: Rect) -> Option<usize> {
        if r.w <= 0. || r.h < 34. {
            return None;
        }
        self.page = ((r.h + 6.) / 40.).floor() as usize;
        let start = self.selected.saturating_sub(self.page - 1);
        if self.matches.is_empty() {
            p.label(r, "No matching commands");
        }
        for (line, &i) in self.matches.iter().skip(start).take(self.page).enumerate() {
            if p.button_part(
                (id, i),
                Rect::new(r.x, r.y + 40. * line as f32, r.w, 34.),
                &self.names[i],
                self.selected == start + line,
            ) {
                self.selected = start + line;
                return Some(i);
            }
        }
        None
    }
}
#[test]
fn ranked_search_preserves_indices_and_wraps() {
    let mut c = Commands::new(&["Open image", "Image", "Image settings", "Aç dosya"]);
    c.filter("IMAGE");
    assert_eq!(c.current(), Some(1));
    c.navigate(NamedKey::ArrowUp);
    assert_eq!(c.current(), Some(0));
    c.filter("dos aç");
    assert_eq!(c.current(), Some(3));
    c.filter("absent");
    c.navigate(NamedKey::End);
    assert_eq!(c.current(), None);
}
