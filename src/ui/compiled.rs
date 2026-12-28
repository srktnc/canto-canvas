use super::*;
use crate::compiler::CompiledNode;

impl Ui {
    /// Call before the replacement's first layout, which clamps scroll
    /// offsets to the new content. Never carry pointer capture across edits.
    pub fn inherit_state(&mut self, previous: &Self) {
        self.set_dark(previous.dark);
        self.focus_visible = previous.focus_visible;
        for (index, current) in self.elements.iter_mut().enumerate() {
            let Some(&old_index) = previous.index.get(&current.id) else {
                continue;
            };
            let old = &previous.elements[old_index];
            if old.tag != current.tag {
                continue;
            }
            current.checked = old.checked;
            current.value = old.value;
            current.scroll = old.scroll;
            if previous.focus == Some(old_index) && !current.disabled {
                self.focus = Some(index);
            }
            if let Some((selected, start, end)) = previous.selection
                && selected == old_index
                && current.text == old.text
            {
                self.selection = Some((index, start, end));
            }
        }
    }

    pub(crate) fn validate_replacement(&mut self, previous: &Self) -> Result<(), String> {
        if let Some((w, h)) = previous.size.or(previous.text_viewport) {
            self.try_layout(w, h)?;
        }
        Ok(())
    }

    pub(crate) fn same_node(&self, other: &Self, id: &str) -> bool {
        self.get(id)
            .zip(other.get(id))
            .is_some_and(|(a, b)| a.tag == b.tag)
    }

    /// Create a retained tree from the compiler's preorder stream. Dynamic
    /// conditionals and repeated rows affect depth, not the stylesheet indices.
    #[doc(hidden)]
    pub fn from_compiled(css: &str, nodes: Vec<CompiledNode<'_>>) -> Result<Self, String> {
        Self::from_compiled_styled(css, nodes, &[])
    }

    /// Inline declarations indexed by the actual, expanded preorder stream.
    #[doc(hidden)]
    pub fn from_compiled_styled(
        css: &str,
        nodes: Vec<CompiledNode<'_>>,
        inline: &[(usize, &str)],
    ) -> Result<Self, String> {
        if nodes.is_empty() {
            return Err("empty compiled view".into());
        }
        let mut ui = Self::empty(Sheet::parse(css)?);
        for &(i, style) in inline {
            if i >= nodes.len() {
                return Err(format!("invalid inline node {i}"));
            }
            ui.retain_inline(i, style)?;
        }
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
        if !id.is_empty() && self.index.insert(id.to_string(), index).is_some() {
            return Err(format!("duplicate id {id}"));
        }
        if rules.iter().any(|&i| i >= self.sheet.rule_count()) {
            return Err("stale compiled CSS rule index".into());
        }
        let style = if let Some(j) = self.style_peer(index, 0, parent, &rules, &text) {
            Rc::clone(&self.elements[j].style)
        } else {
            Rc::new(self.sheet.resolve_inline(
                &rules,
                parent.map(|i| self.elements[i].style.as_ref()),
                crate::values::Context {
                    root: self.elements.first().map_or(14., |r| r.style.size),
                    ..Default::default()
                },
                self.cascade.inline(index),
            )?)
        };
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
