use crate::{
    paint::{Canvas, Paint, Rect},
    style::{Sheet, Style},
};
use taffy::prelude::{AvailableSpace, NodeId, Size, TaffyTree, length};

pub struct Element {
    pub tag: String,
    pub id: String,
    pub text: String,
    pub bounds: Rect,
    parent: Option<usize>,
    node: NodeId,
    style: Style,
}
pub struct Ui {
    tree: TaffyTree<()>,
    elements: Vec<Element>,
    size: Option<(f32, f32)>,
}
impl Ui {
    pub fn parse(xml: &str, css: &str) -> Result<Self, String> {
        let doc = roxmltree::Document::parse(xml).map_err(|e| e.to_string())?;
        let mut ui = Self {
            tree: TaffyTree::new(),
            elements: vec![],
            size: None,
        };
        ui.build(doc.root_element(), None, &Sheet::parse(css)?)?;
        Ok(ui)
    }
    fn build(
        &mut self,
        el: roxmltree::Node<'_, '_>,
        parent: Option<usize>,
        sheet: &Sheet,
    ) -> Result<NodeId, String> {
        let tag = el.tag_name().name();
        let id = el.attribute("id").unwrap_or("");
        if !id.is_empty() && self.elements.iter().any(|e| e.id == id) {
            return Err(format!("duplicate id {id}"));
        }
        let style = sheet.resolve(tag, id, el.attribute("class").unwrap_or(""))?;
        let node = self.tree.new_leaf(style.layout.clone()).unwrap();
        let index = self.elements.len();
        self.elements.push(Element {
            tag: tag.into(),
            id: id.into(),
            text: el.text().unwrap_or("").trim().into(),
            bounds: Rect::default(),
            parent,
            node,
            style,
        });
        for child in el.children().filter(|c| c.is_element()) {
            let child = self.build(child, Some(index), sheet)?;
            self.tree.add_child(node, child).unwrap();
        }
        Ok(node)
    }
    pub fn layout(&mut self, w: f32, h: f32) {
        if self.size == Some((w, h)) {
            return;
        }
        let root = &self.elements[0];
        let mut style = root.style.layout.clone();
        style.size = Size {
            width: length(w),
            height: length(h),
        };
        self.tree.set_style(root.node, style).unwrap();
        self.tree
            .compute_layout(
                root.node,
                Size {
                    width: AvailableSpace::Definite(w),
                    height: AvailableSpace::Definite(h),
                },
            )
            .unwrap();
        // Preorder ensures the parent's absolute origin is already known.
        for i in 0..self.elements.len() {
            let el = &self.elements[i];
            let p = el
                .parent
                .map(|j| self.elements[j].bounds)
                .unwrap_or_default();
            let l = self.tree.layout(el.node).unwrap();
            self.elements[i].bounds = Rect::new(
                p.x + l.location.x,
                p.y + l.location.y,
                l.size.width,
                l.size.height,
            );
        }
        self.size = Some((w, h));
    }
    pub fn elements(&self) -> &[Element] {
        &self.elements
    }
    pub fn draw(&self, c: &mut Canvas, mut custom: impl FnMut(&mut Canvas, &Element)) {
        for el in &self.elements {
            let s = &el.style;
            let r = el.bounds;
            if let Some(bg) = s.bg {
                c.rect(r, s.radius, &Paint::color(bg));
            }
            if let Some(border) = s.border {
                let mut path = crate::paint::Path::new();
                let b = r.inset(0.5);
                path.rounded_rect(b.x, b.y, b.w, b.h, s.radius);
                c.vg.stroke_path(&path, &Paint::color(border));
            }
            if !el.text.is_empty() {
                c.text(
                    r,
                    &el.text,
                    c.font(s.color, s.size, s.weight, s.serif),
                    s.align,
                );
            }
            if el.tag == "Canvas" {
                custom(c, el);
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn nested_boxes_follow_parent_size_and_selector_priority() {
        let mut ui=Ui::parse(r#"<Box><Box class="row"><Text id="a">Hi</Text><Box class="fill"/></Box></Box>"#,
            "#a{width:40px} Text{width:20px} Box{padding:5px} .row{flex-direction:row;gap:8px} .fill{flex-grow:1}").unwrap();
        for w in [200., 300.] {
            ui.layout(w, 100.);
            assert_eq!(ui.elements[3].bounds.x, 58.);
            assert_eq!(ui.elements[3].bounds.w, w - 68.);
        }
    }
    #[test]
    fn reject_invalid_documents() {
        assert!(Ui::parse("<Box>", "").is_err());
        assert!(Ui::parse("<Box/>", "Box { backgrond: #123456; }").is_err());
        assert!(Ui::parse("<Box id='a'><Text id='a'/></Box>", "").is_err());
    }
}
