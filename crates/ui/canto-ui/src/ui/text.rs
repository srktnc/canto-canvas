//! Retained mixed-style paragraphs and grapheme-safe selections.
use super::{Ui, revision};
pub use crate::typography::paragraph::{Paragraph, RichEditor, SpanStyle};
use unicode_segmentation::UnicodeSegmentation;

impl Ui {
    /// Insertion caret in untransformed layout coordinates after layout.
    /// Hosts may use this rectangle for a custom caret or IME placement.
    pub fn paragraph_caret(&self, id: &str) -> Option<crate::Rect> {
        let &index = self.index.get(id)?;
        let range = self.selection_range(id)?;
        if !range.is_empty() {
            return None;
        }
        let el = &self.elements[index];
        let p = self
            .paragraphs
            .get(&index)
            .filter(|p| p.text() == el.text)?;
        Some(p.caret_rect(&self.fonts, &el.style, el.content, range.start))
    }
    /// Logical UTF-8 selection in the requested text node, including a collapsed caret.
    pub fn selection_range(&self, id: &str) -> Option<std::ops::Range<usize>> {
        let (i, a, b) = self.selection?;
        (self.index.get(id) == Some(&i)).then_some(a.min(b)..a.max(b))
    }
    /// Replace the content of a leaf. Validation happens before existing text
    /// or selection changes. Use set_text to restore ordinary CSS text.
    pub fn set_paragraph(&mut self, id: &str, paragraph: Paragraph) -> Result<(), String> {
        let &index = self
            .index
            .get(id)
            .ok_or_else(|| format!("unknown element {id}"))?;
        if !self.elements[index].children.is_empty() {
            return Err("a paragraph requires a leaf element".into());
        }
        paragraph.validate()?;
        self.set_text(id, &paragraph.text);
        self.paragraphs.insert(index, paragraph);
        self.tree.mark_dirty(self.elements[index].node).unwrap();
        self.elements[index].dirty = true;
        self.revision = revision();
        self.size = None;
        self.selection = None;
        Ok(())
    }
    /// Return the application link identifier under a viewport point.
    pub fn link_at(&self, x: f32, y: f32) -> Option<&str> {
        let i = self.inspect_at(x, y)?;
        let el = &self.elements[i];
        let paragraph = self.paragraphs.get(&i).filter(|p| p.text() == el.text)?;
        let (x, y) = el.local(self.world(i), x, y)?;
        paragraph.hit(&self.fonts, &el.style, el.content, x, y).1
    }
    /// Select a logical byte range, allowing reverse selections. Reject endpoints
    /// inside a grapheme, out of bounds, or in a user-select:none element.
    pub fn select_text(&mut self, id: &str, anchor: usize, caret: usize) -> bool {
        let Some(&i) = self.index.get(id) else {
            return false;
        };
        let el = &self.elements[i];
        let valid =
            |pos| pos == el.text.len() || el.text.grapheme_indices(true).any(|(i, _)| i == pos);
        if !el.style.text.selectable || !valid(anchor) || !valid(caret) {
            return false;
        }
        self.selecting = false;
        self.selection = Some((i, anchor, caret));
        self.revision = revision();
        true
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::ui::Pointer;

    #[test]
    fn rich_text_measure_wrap_links_and_copy() {
        let mut ui = Ui::parse("<Text id='t'/>", "Text{text-align:left;font-size:16px}").unwrap();
        let mut p = Paragraph::new();
        p.push_text(
            "go",
            SpanStyle {
                link: Some("docs".into()),
                weight: Some(800.),
                ..Default::default()
            },
        )
        .push_image("badge", 24., 32.)
        .push_emoji("👩🏽‍💻", "dev", 24.)
        .unwrap()
        .push_text(
            "e\u{301}",
            SpanStyle {
                size: Some(24.),
                ..Default::default()
            },
        );
        let source = p.text().to_owned();
        ui.set_paragraph("t", p).unwrap();
        ui.layout(300., 60.);
        assert_eq!(ui.link_at(2., 30.), Some("docs"));
        assert_eq!(ui.link_at(40., 30.), None);
        ui.pointer(0., 30., Pointer::Down);
        ui.pointer(290., 30., Pointer::Up);
        assert_eq!(ui.selected_text(), Some(source.as_str()));
        assert!(!ui.select_text("t", 5, 9));
        assert!(ui.select_text("t", source.len() - 3, 5));
        assert_eq!(ui.selected_text(), Some("👩🏽‍💻"));
        let s = &ui.elements[0].style;
        let p = &ui.paragraphs[&0];
        assert!(p.measure(&ui.fonts, s, Some(26.)).1 > p.measure(&ui.fonts, s, None).1);
        ui.set_text("t", &source);
        assert!(ui.paragraphs.is_empty());
        assert!(ui.selected_text().is_none());
    }

    #[test]
    fn validation_is_atomic_and_plain_selection_is_unicode_safe() {
        let mut ui = Ui::parse("<Text id='t'>before</Text>", "").unwrap();
        let mut p = Paragraph::new();
        p.push_text("e", Default::default())
            .push_text("\u{301}", Default::default());
        assert!(ui.set_paragraph("t", p).is_err());
        assert_eq!(ui.get("t").unwrap().text, "before");
        ui.set_text("t", "🇹🇷e\u{301}");
        assert!(!ui.select_text("t", 0, 4));
        assert!(ui.select_text("t", 0, 8));
        assert_eq!(ui.selected_text(), Some("🇹🇷"));
    }

    #[test]
    #[ignore = "requires a GPU and system color emoji font"]
    fn system_emoji_reach_plain_and_rich_gpu_text() {
        use crate::{paint::Canvas, ui::SurfaceCache, window::Gpu};
        let (gpu, _) = Gpu::new(&wgpu::Instance::default(), None);
        let mut canvas = Canvas::new(&gpu);
        let mut cache = SurfaceCache::default();
        let mut ui = Ui::parse(
            "<Text id='t'/>",
            "Text{background:black;color:white;text-align:left;font-size:40px}",
        )
        .unwrap();
        let text = "🦀👩🏽‍💻";
        ui.set_text("t", text);
        for (rich, scale) in [(false, 1.), (true, 1.), (true, 2.)] {
            if rich {
                let mut paragraph = Paragraph::new();
                paragraph.push_text(
                    text,
                    SpanStyle {
                        link: Some("emoji".into()),
                        ..Default::default()
                    },
                );
                ui.set_paragraph("t", paragraph).unwrap();
            }
            let w = (100. * scale) as u32;
            cache
                .render(
                    &gpu,
                    &mut canvas,
                    &mut ui,
                    [w, (60. * scale) as u32],
                    scale,
                    Default::default(),
                )
                .unwrap();
            let data = crate::snapshot::read_rgba(&gpu, cache.texture().unwrap()).unwrap();
            for i in 0..2 {
                let size = (40. * scale) as usize;
                let colored = data
                    .as_chunks::<4>()
                    .0
                    .chunks_exact(w as usize)
                    .flat_map(|row| &row[i * size..(i + 1) * size])
                    .filter(|p| p[0].abs_diff(p[1]).max(p[1].abs_diff(p[2])) > 40)
                    .count();
                assert!(
                    colored > size * size / 10,
                    "{rich} {scale} cluster {i} had {colored} colored pixels"
                );
            }
            if rich {
                assert_eq!(ui.link_at(66., 30.), Some("emoji"));
            }
            ui.pointer(41., 30., Pointer::Down);
            ui.pointer(79., 30., Pointer::Up);
            assert_eq!(ui.selected_text(), Some("👩🏽‍💻"));
        }
    }

    #[test]
    #[ignore = "requires a GPU"]
    fn rich_runs_and_replaced_inline_images_reach_gpu() {
        use crate::{
            paint::{Canvas, Color},
            ui::{Damage, SurfaceCache},
            window::Gpu,
        };
        let (gpu, _) = Gpu::new(&wgpu::Instance::default(), None);
        let mut canvas = Canvas::new(&gpu);
        let mut cache = SurfaceCache::default();
        let mut ui = Ui::parse("<Text id='t'/>", "Text{background:black;font-size:20px}").unwrap();
        let mut p = Paragraph::new();
        p.push_text(
            "Hello",
            SpanStyle {
                color: Some(Color::hex("ff0000")),
                ..Default::default()
            },
        )
        .push_image("badge", 16., 16.);
        ui.set_paragraph("t", p).unwrap();
        for (color, channel) in [("lime", 1), ("blue", 2)] {
            let svg = format!(
                r#"<svg xmlns="http://www.w3.org/2000/svg" width="8" height="8"><rect width="8" height="8" fill="{color}"/></svg>"#
            );
            canvas.load_image("badge", svg.as_bytes()).unwrap();
            let damage = cache
                .render(
                    &gpu,
                    &mut canvas,
                    &mut ui,
                    [160, 48],
                    1.,
                    Default::default(),
                )
                .unwrap();
            assert_eq!(damage, Damage::Full);
            let data = crate::snapshot::read_rgba(&gpu, cache.texture().unwrap()).unwrap();
            let pixels = data.as_chunks::<4>().0;
            assert!(pixels.iter().filter(|p| p[0] > 150).count() > 40);
            assert!(pixels.iter().filter(|p| p[channel] > 150).count() > 180);
        }
    }
}
