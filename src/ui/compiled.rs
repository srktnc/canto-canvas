use super::*;
use crate::compiler::CompiledNode;

impl Ui {
    /// Create a retained tree from the compiler's preorder stream. Dynamic
    /// conditionals and repeated rows affect depth, not the stylesheet indices.
    #[doc(hidden)]
    pub fn from_compiled(css: &str, nodes: Vec<CompiledNode<'_>>) -> Result<Self, String> {
        if nodes.is_empty() {
            return Err("empty compiled view".into());
        }
        let mut ui = Self::empty(Sheet::parse(css)?);
        ui.elements.reserve(nodes.len());
        let mut ancestors = Vec::<usize>::new();
        for element in nodes {
            let i = ui.elements.len();
            if (element.depth == 0 && i > 0)
                || element.depth > ancestors.len()
                || element.depth > 128
            {
                return Err(format!("invalid compiled depth at node {i}"));
            }
            while ancestors.len() > element.depth {
                ui.elements[ancestors.pop().unwrap()].subtree_end = i;
            }
            ui.append_compiled(element, ancestors.last().copied())?;
            ancestors.push(i);
        }
        for ancestor in ancestors {
            ui.elements[ancestor].subtree_end = ui.elements.len();
        }
        ui.refresh_dynamic();
        Ok(ui)
    }

    pub(super) fn append_compiled(
        &mut self,
        el: CompiledNode<'_>,
        parent: Option<usize>,
    ) -> Result<NodeId, String> {
        let CompiledNode {
            tag,
            id,
            rules,
            text,
            disabled,
            src,
            ..
        } = el;
        let index = self.elements.len();
        if matches!(tag, "Button" | "Slider") && id.is_empty() {
            return Err(format!("{tag} needs an id"));
        }
        if !id.is_empty() && self.index.insert(id.into(), index).is_some() {
            return Err(format!("duplicate id {id}"));
        }
        if rules.iter().any(|&i| i >= self.sheet.rule_count()) {
            return Err("stale compiled CSS rule index".into());
        }
        let style = self.sheet.resolve(
            &rules,
            parent.map(|i| &self.elements[i].style),
            crate::values::Context {
                root: self.elements.first().map_or(14., |r| r.style.size),
                ..Default::default()
            },
        )?;
        style.validate_projection(parent.is_none() && tag == "ProjectedScene")?;
        let node = self
            .tree
            .new_leaf_with_context(style.layout.clone(), index)
            .unwrap();
        self.elements.push(Element {
            tag: tag.into(),
            id: id.into(),
            text,
            bounds: Rect::default(),
            checked: false,
            value: 0.,
            parent,
            dirty: true,
            subtree_end: index + 1,
            children: vec![],
            content: Rect::default(),
            scroll: (0., 0.),
            limit: (0., 0.),
            local_matrix: Transform2D::identity(),
            progress: 0.,
            world: Transform2D::identity(),
            node,
            visual: style.base,
            motion: None,
            style,
            rules,
            src: src.to_owned(),
            layout_motion: Default::default(),
            disabled,
        });
        if let Some(i) = parent {
            self.elements[i].children.push(index);
            self.tree.add_child(self.elements[i].node, node).unwrap();
        }
        Ok(node)
    }
}
