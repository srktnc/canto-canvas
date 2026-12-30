#[cfg(all(test, target_os = "macos"))]
use super::*;
pub(super) use canto_paint::mixed::{MixedLine, parts};
#[cfg(all(test, target_os = "macos"))]
mod tests {
    use super::*;
    #[test]
    fn rtl_emoji_is_one_selectable_cell_in_plain_and_rich_lines() {
        let fonts = Fonts::default();
        let s = Style::default();
        let p = s.text.paint(&fonts, None, s.size, s.weight, s.color);
        let text = "אב👩🏽‍💻גד";
        let mixed = fonts.mixed(text, &p).unwrap();
        let map = mixed.map(text);
        let range = 4..text.len() - 4;
        let spans = map.highlight(range.clone());
        assert_eq!(spans.len(), 1);
        let [(x, w)] = spans[..] else { unreachable!() };
        assert!((w - s.size).abs() < 0.001);
        let r = Rect::new(0., 0., mixed.width, 40.);
        let mut para = paragraph::Paragraph::new();
        para.push_text(text, Default::default());
        for (dx, pos) in [(0.2, range.end), (0.8, range.start)] {
            let at = x + dx * w;
            assert_eq!(s.text.index_at(&fonts, r, text, &s, at, 10.), pos);
            assert_eq!(para.hit(&fonts, &s, r, at, 10.).0, pos);
        }
    }
}
