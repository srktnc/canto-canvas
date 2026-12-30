//! Search, keyboard selection and bounded popup drawing for a stable command list.
use super::*;
use canto_editor_view::Editor;
pub struct Commands(canto_commands::Commands);
impl Commands {
    pub fn new(names: &[&str]) -> Self {
        Self(canto_commands::Commands::new(names))
    }
    pub fn filter(&mut self, query: &str) {
        self.0.filter(query)
    }
    pub fn current(&self) -> Option<usize> {
        self.0.current()
    }
    pub fn navigate(&mut self, key: NamedKey) -> bool {
        use canto_commands::Navigation as Nav;
        self.0.navigate(match key {
            NamedKey::ArrowDown => Nav::ArrowDown,
            NamedKey::ArrowUp => Nav::ArrowUp,
            NamedKey::PageDown => Nav::PageDown,
            NamedKey::PageUp => Nav::PageUp,
            NamedKey::Home => Nav::Home,
            NamedKey::End => Nav::End,
            _ => return false,
        })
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
        let h = p.area.h.min(self.0.len() as f32 * 40. + 8.);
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
        self.0.set_page(((r.h + 6.) / 40.).floor() as usize);
        if self.current().is_none() {
            p.label(r, "No matching commands");
        }
        let mut clicked = None;
        for (line, (i, name, selected)) in self.0.page().enumerate() {
            if p.button_part(
                (id, i),
                Rect::new(r.x, r.y + 40. * line as f32, r.w, 34.),
                name,
                selected,
            ) {
                clicked = Some(i);
                break;
            }
        }
        if let Some(i) = clicked {
            self.0.select(i);
        }
        clicked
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
