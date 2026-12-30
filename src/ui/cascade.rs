//! Retained XML attributes, live selector matching and inline declarations.
use super::*;
use crate::css::{self, Decl, Subject};
use std::ops::Range;

/// Counts for the last layout that performed work. Cached calls preserve them.
#[derive(Default, Clone, Copy, Debug, PartialEq, Eq)]
pub struct LayoutStats {
    pub styles_resolved: usize,
    pub layout_passes: usize,
    pub leaves_measured: usize,
}
#[derive(Default)]
pub(super) struct Changes {
    pub measure: bool,
    pub reorder: bool,
}
#[derive(Default)]
pub(super) struct Cascade {
    pub(super) stats: LayoutStats,
    pub(super) xml: bool,
    pub(super) tabs: std::cell::OnceCell<Vec<usize>>,
    attrs: HashMap<usize, Vec<(String, String)>>,
    inline: HashMap<usize, Vec<Decl>>,
    states: (Option<usize>, Option<usize>, Option<usize>, bool),
    pub(super) hovered: Option<usize>,
    rematch: Vec<Range<usize>>,
    pub(super) dirty: Vec<Range<usize>>,
}
impl Cascade {
    pub(super) fn inline(&self, i: usize) -> &[Decl] {
        self.inline.get(&i).map_or(&[], Vec::as_slice)
    }
    fn mark(&mut self, i: usize, end: usize) {
        self.dirty.push(i..end);
    }
}
// DOM preorder makes every inherited subtree contiguous. Coalesce only
// overlapping or adjacent subtrees, preserving gaps between unrelated edits.
fn coalesce(ranges: &mut Vec<Range<usize>>) {
    ranges.sort_unstable_by_key(|r| r.start);
    ranges.dedup_by(|next, prev| {
        if next.start > prev.end {
            return false;
        }
        prev.end = prev.end.max(next.end);
        true
    });
}

#[derive(Clone, Copy)]
struct Live<'a>(&'a Ui, usize);
impl Live<'_> {
    fn at(self, i: usize) -> Self {
        Self(self.0, i)
    }
    fn contains(self, i: Option<usize>) -> bool {
        i.is_some_and(|j| (self.1..self.0.elements[self.1].subtree_end).contains(&j))
    }
    fn real(self) -> bool {
        !self.0.elements[self.1].tag.starts_with("::")
    }
}
impl Subject for Live<'_> {
    fn tag(&self) -> &str {
        &self.0.elements[self.1].tag
    }
    fn attr(&self, name: &str) -> Option<&str> {
        self.0.attribute(self.1, name)
    }
    fn empty(self) -> bool {
        let el = &self.0.elements[self.1];
        el.text.is_empty()
            && el
                .children
                .iter()
                .all(|&j| !self.at(j).real() && self.at(j).tag() != "::text")
    }
    fn parent_element(self) -> Option<Self> {
        self.0.elements[self.1].parent.map(|j| self.at(j))
    }
    fn next_sibling_element(self) -> Option<Self> {
        let j = self.0.elements[self.1].subtree_end;
        (j < self.0.elements[self.parent_element()?.1].subtree_end && self.at(j).real())
            .then(|| self.at(j))
    }
    fn prev_sibling_element(self) -> Option<Self> {
        let p = self.parent_element()?.1;
        let mut j = self.1 - 1;
        if j == p {
            return None;
        }
        while self.0.elements[j].parent != Some(p) {
            j = self.0.elements[j].parent?;
        }
        self.at(j).real().then(|| self.at(j))
    }
    fn first_child_element(self) -> Option<Self> {
        let mut i = self.1 + 1;
        while i < self.0.elements[self.1].subtree_end {
            if self.at(i).real() {
                return Some(self.at(i));
            }
            i = self.0.elements[i].subtree_end;
        }
        None
    }
    fn state(self, name: &str) -> bool {
        match name {
            ":hover" => self.contains(self.0.cascade.hovered),
            ":active" => self.contains(self.0.pressed),
            ":focus" => self.0.focus == Some(self.1),
            ":focus-visible" => self.0.focus == Some(self.1) && self.0.focus_visible,
            ":focus-within" => self.contains(self.0.focus),
            ":checked" => self.0.elements[self.1].checked,
            _ => false,
        }
    }
}
impl Ui {
    pub fn layout_stats(&self) -> LayoutStats {
        self.cascade.stats
    }
    /// Skip unsupported declarations on matched rules, preserving strict
    /// validation for malformed syntax and value errors.
    pub fn parse_tolerant(xml: &str, css: &str) -> Result<Self, String> {
        let doc = roxmltree::Document::parse(xml).map_err(|e| e.to_string())?;
        let mut sheet = Sheet::parse(css)?;
        sheet.warnings = Some(Default::default());
        let mut ui = Self::empty(sheet, doc.descendants().filter(|n| n.is_element()).count());
        ui.build(doc.root_element(), None)?;
        ui.cascade.xml = true;
        ui.refresh_dynamic();
        Ok(ui)
    }
    /// Includes newly matched declarations after a responsive layout or state change.
    pub fn css_warnings(&self) -> Vec<crate::stylesheet::CssWarning> {
        self.sheet
            .warnings
            .as_ref()
            .map(|w| w.borrow().clone())
            .unwrap_or_default()
    }
    /// Apply semantic attributes from the expanded compiler stream.
    #[doc(hidden)]
    pub fn retain_metadata(&mut self, items: &[(usize, &str, &str)]) -> Result<(), String> {
        if items.iter().any(|(i, _, _)| *i >= self.elements.len()) {
            return Err("invalid metadata node".into());
        }
        self.cascade.tabs.take();
        for &(i, name, value) in items {
            self.cascade
                .attrs
                .entry(i)
                .or_default()
                .push((name.into(), value.into()));
        }
        Ok(())
    }
    /// Read a retained attribute by node index.
    pub fn attribute(&self, index: usize, name: &str) -> Option<&str> {
        self.cascade
            .attrs
            .get(&index)?
            .iter()
            .find(|(k, _)| k == name)
            .map(|(_, v)| v.as_str())
    }
    pub(super) fn retain_attributes(
        &mut self,
        i: usize,
        node: roxmltree::Node<'_, '_>,
    ) -> Result<(), String> {
        if node.attributes().len() > 0 {
            self.cascade.attrs.insert(
                i,
                node.attributes()
                    .filter(|a| a.namespace().is_none())
                    .map(|a| (a.name().to_owned(), a.value().to_owned()))
                    .collect(),
            );
        }
        if let Some(style) = node.attribute("style") {
            self.retain_inline(i, style)?;
        }
        Ok(())
    }
    pub(super) fn retain_inline(&mut self, i: usize, style: &str) -> Result<(), String> {
        self.cascade
            .inline
            .insert(i, css::declarations(&css::tokens(style)?)?);
        self.sheet.note_dependencies(style);
        Ok(())
    }
    /// Replace the class attribute of a runtime XML element. Compiled nodes have no XML metadata.
    pub fn set_class(&mut self, id: &str, classes: &str) -> bool {
        let Some(&i) = self.index.get(id) else {
            return false;
        };
        if !self.cascade.xml {
            return false;
        }
        let attrs = self.cascade.attrs.entry(i).or_default();
        if let Some((_, old)) = attrs.iter_mut().find(|(name, _)| name == "class") {
            if old == classes {
                return true;
            }
            classes.clone_into(old);
        } else {
            attrs.push(("class".into(), classes.into()));
        }
        self.request_rematch(i);
        true
    }
    /// Enable or disable one class token without replacing the other classes.
    /// Returns false for invalid tokens or missing XML metadata.
    pub fn toggle_class(&mut self, id: &str, token: &str, enabled: bool) -> bool {
        if token.is_empty() || token.chars().any(|c| c.is_ascii_whitespace()) || !self.cascade.xml {
            return false;
        }
        let Some(&i) = self.index.get(id) else {
            return false;
        };
        let old = self.attribute(i, "class").unwrap_or_default();
        if old.split_ascii_whitespace().any(|c| c == token) == enabled {
            return true;
        }
        let mut classes = old
            .split_ascii_whitespace()
            .filter(|c| *c != token)
            .collect::<Vec<_>>();
        if enabled {
            classes.push(token)
        }
        self.set_class(id, &classes.join(" "))
    }
    /// Set one inline property. Parse exactly one declaration to avoid accidentally
    /// applying additional declarations in a value. Resolution happens at layout.
    pub fn set_property(&mut self, id: &str, name: &str, value: &str) -> Result<(), String> {
        let i = *self
            .index
            .get(id)
            .ok_or_else(|| format!("unknown element {id}"))?;
        if name.starts_with("--") {
            return self.set_variable(id, name, value);
        }
        let source = format!("{name}:{value}");
        let mut decls = css::declarations(&css::tokens(&source)?)?;
        if decls.len() != 1 || !decls[0].name.eq_ignore_ascii_case(name) {
            return Err("expected one property".into());
        }
        self.sheet.note_dependencies(&source);
        let decl = decls.remove(0);
        let list = self.cascade.inline.entry(i).or_default();
        list.retain(|d| d.name != decl.name);
        list.push(decl);
        self.cascade.mark(i, self.elements[i].subtree_end);
        Ok(())
    }
    /// Replace inline declarations. Value validation runs during try_layout.
    pub fn set_inline_style(&mut self, id: &str, style: &str) -> Result<(), String> {
        let i = *self
            .index
            .get(id)
            .ok_or_else(|| format!("unknown element {id}"))?;
        let decls = css::declarations(&css::tokens(style)?)?;
        self.sheet.note_dependencies(style);
        self.cascade.inline.insert(i, decls);
        self.cascade.mark(i, self.elements[i].subtree_end);
        Ok(())
    }
    /// Override an inherited CSS custom property at one element.
    pub fn set_variable(&mut self, id: &str, name: &str, value: &str) -> Result<(), String> {
        let i = *self
            .index
            .get(id)
            .ok_or_else(|| format!("unknown element {id}"))?;
        let parts = css::tokens(value)?;
        if !name.starts_with("--")
            || name.len() == 2
            || css::tokens(name)?.len() != 1
            || css::trim(&parts).is_empty()
            || parts
                .iter()
                .any(|p| matches!(p.raw.as_str(), ";" | "{" | "!"))
        {
            return Err("invalid custom property".into());
        }
        self.sheet.note_dependencies(value);
        let decls = self.cascade.inline.entry(i).or_default();
        decls.retain(|d| d.name != name);
        decls.push(Decl {
            location: (1, 1),
            name: name.into(),
            value: css::trim(&parts).to_vec(),
            important: false,
        });
        self.cascade.mark(i, self.elements[i].subtree_end);
        Ok(())
    }
    /// Remove an inline custom property and restore the cascade.
    pub fn remove_variable(&mut self, id: &str, name: &str) -> bool {
        let Some(&i) = self.index.get(id) else {
            return false;
        };
        let Some(decls) = self.cascade.inline.get_mut(&i) else {
            return false;
        };
        let old = decls.len();
        decls.retain(|d| d.name != name || !name.starts_with("--"));
        if old == decls.len() {
            return false;
        }
        self.cascade.mark(i, self.elements[i].subtree_end);
        true
    }
    pub fn set_checked(&mut self, id: &str, checked: bool) -> bool {
        if self.get(id).is_some_and(|el| el.checked == checked) {
            return true;
        }
        let Some(el) = self.get_mut(id) else {
            return false;
        };
        el.checked = checked;
        true
    }
    pub(super) fn request_rematch(&mut self, i: usize) {
        let end = if self.sheet.scan_siblings {
            self.elements[i]
                .parent
                .map_or(self.elements.len(), |p| self.elements[p].subtree_end)
        } else {
            self.elements[i].subtree_end
        };
        self.cascade.rematch.push(i..end);
        if self.sheet.scan_ancestors {
            let mut parent = self.elements[i].parent;
            while let Some(p) = parent {
                self.cascade.rematch.push(p..p + 1);
                parent = self.elements[p].parent;
            }
        }
    }
    pub(super) fn match_changes(&mut self) {
        let states = (
            self.cascade.hovered,
            self.pressed,
            self.focus,
            self.focus_visible,
        );
        if self.sheet.live && states != self.cascade.states {
            let old = std::mem::replace(&mut self.cascade.states, states);
            if self.sheet.complex_states {
                self.request_rematch(0);
            } else {
                // Hover, active and focus-within include ancestors. Recheck
                // both paths when an event moves or drops a target.
                for mut node in [old.0, old.1, old.2, states.0, states.1, states.2] {
                    while let Some(i) = node {
                        self.cascade.rematch.push(i..i + 1);
                        node = self.elements[i].parent;
                    }
                }
            }
        }
        if self.cascade.rematch.is_empty() {
            return;
        }
        if !self.cascade.xml {
            self.cascade.rematch.clear();
            return;
        }
        let mut ranges = std::mem::take(&mut self.cascade.rematch);
        if self.sheet.scan_tree {
            ranges.clear();
            ranges.push(0..self.elements.len());
        } else {
            coalesce(&mut ranges)
        }
        for i in ranges.drain(..).flatten() {
            let node = Live(self, i);
            if !node.real() {
                continue;
            }
            let rules = self.sheet.matching(node);
            if rules != self.elements[i].rules {
                self.cascade.mark(i, self.elements[i].subtree_end);
                self.elements[i].rules = rules;
            }
        }
        self.cascade.rematch = ranges;
    }
    pub(super) fn sync_cascade(&mut self) {
        if let Some((w, h)) = self.size {
            self.layout(w, h);
        }
    }
    // Only consider siblings already resolved in this pass. Their parent
    // supplies identical inheritance, container size and viewport context.
    // Keep label wrapping private and preserve tolerant-mode diagnostics.
    pub(super) fn style_peer(
        &self,
        index: usize,
        start: usize,
        parent: Option<usize>,
        rules: &[usize],
        text: &str,
    ) -> Option<usize> {
        if parent.is_none()
            || !text.is_empty()
            || !self.cascade.inline(index).is_empty()
            || self.sheet.warnings.is_some()
        {
            return None;
        }
        (start..index).rev().take(4).find(|&j| {
            let e = &self.elements[j];
            e.parent == parent
                && e.rules == rules
                && e.text.is_empty()
                && self.cascade.inline(j).is_empty()
        })
    }

    pub(super) fn resolve_changes(
        &mut self,
        w: f32,
        h: f32,
        pass: usize,
    ) -> Result<Changes, String> {
        let all = 0..self.elements.len();
        let ranges = if self.size == Some((w, h))
            && !self.sheet.parent_dependent
            && !self.cascade.dirty.is_empty()
        {
            coalesce(&mut self.cascade.dirty);
            self.cascade.dirty.as_slice()
        } else {
            std::slice::from_ref(&all)
        };
        let mut next: Vec<Rc<Style>> = Vec::with_capacity(ranges.iter().map(Range::len).sum());
        let mut ctx = crate::values::Context {
            viewport: (w, h),
            parent: (w, h),
            dark: self.dark,
            root: self.elements[0].style.size,
            ..Default::default()
        };
        // Stage every range before mutating any element so errors remain atomic.
        for range in ranges {
            let start = range.start;
            let offset = next.len();
            for i in range.clone() {
                let el = &self.elements[i];
                if pass > 0
                    && let Some(j) = el.parent
                {
                    let r = self.elements[j].content;
                    ctx.parent = (r.w, r.h);
                }
                let parent = el.parent.map(|j| {
                    if j < start {
                        &self.elements[j].style
                    } else {
                        &next[offset + (j - start)]
                    }
                });
                let style =
                    if let Some(j) = self.style_peer(i, start, el.parent, &el.rules, &el.text) {
                        Rc::clone(&next[offset + (j - start)])
                    } else {
                        Rc::new(self.sheet.resolve_inline(
                            &el.rules,
                            parent.map(Rc::as_ref),
                            ctx,
                            self.cascade.inline(i),
                        )?)
                    };
                style.validate_projection(el.parent.is_none() && el.tag == "ProjectedScene")?;
                if i == 0 {
                    ctx.root = style.size;
                }
                next.push(style);
            }
        }
        let mut changes = Changes::default();
        self.cascade.stats.styles_resolved += next.len();
        for (index, style) in ranges.iter().cloned().flatten().zip(next) {
            self.rebuild_groups |= self.affects_group(index)
                || self.elements[index].style.is_dynamic()
                || style.is_dynamic();
            let el = &mut self.elements[index];
            let layout = style.layout != el.style.layout || style.flow != el.style.flow;
            changes.reorder |= style.order != el.style.order || style.z != el.style.z;
            let text = (!el.text.is_empty() || self.paragraphs.contains_key(&index))
                && (style.size != el.style.size
                    || style.weight != el.style.weight
                    || style.computed != el.style.computed);
            if layout || text {
                changes.measure = true;
                if let Some(p) = self.paragraphs.get(&index) {
                    p.invalidate();
                }
                if layout && index != 0 {
                    self.tree.set_style(el.node, style.layout.clone()).unwrap();
                } else {
                    self.tree.mark_dirty(el.node).unwrap();
                }
            }
            let old = el.visual;
            if !style.is_dynamic() {
                el.motion = None;
            }
            if el.motion.is_none() {
                el.visual = style.base;
            }
            el.dirty |= layout
                || !old.same_geometry(&el.visual)
                || self.sheet.depth_order
                || style.inverse_perspective != el.style.inverse_perspective;
            el.style = style;
        }
        Ok(changes)
    }
}
#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn sibling_sharing_is_scoped_to_the_parent_and_the_current_pass() {
        let mut ui = Ui::parse(
            "<Window><Row id='p'><Box id='a'/><Box id='b'/></Row><Row class='other'><Box id='c'/></Row></Window>",
            "Row{--w:10px} .other{--w:20px} Box{width:var(--w);height:5px}
            @media(min-width:300px){Row{--w:30px}}"
        ).unwrap();
        let same = |ui: &Ui, a: &str, b: &str| {
            Rc::ptr_eq(&ui.get(a).unwrap().style, &ui.get(b).unwrap().style)
        };
        assert!(same(&ui, "a", "b"));
        assert!(!same(&ui, "b", "c"));
        ui.try_layout(200., 100.).unwrap();
        assert!(same(&ui, "a", "b"));
        assert_eq!(ui.get("a").unwrap().bounds.w, 10.);
        assert_eq!(ui.get("c").unwrap().bounds.w, 20.);
        ui.try_layout(400., 100.).unwrap();
        assert!(same(&ui, "a", "b"));
        assert_eq!(ui.get("b").unwrap().bounds.w, 30.);
        ui.set_inline_style("a", "width:44px").unwrap();
        ui.try_layout(400., 100.).unwrap();
        assert!(!same(&ui, "a", "b"));
        assert_eq!(ui.get("a").unwrap().bounds.w, 44.);
        assert_eq!(ui.get("b").unwrap().bounds.w, 30.);
        ui.set_variable("p", "--w", "57px").unwrap();
        ui.try_layout(400., 100.).unwrap();
        assert_eq!(ui.get("a").unwrap().bounds.w, 44.);
        assert_eq!(ui.get("b").unwrap().bounds.w, 57.);
    }
    #[test]
    fn compiled_styles_skip_inline_rules_and_distinct_text_caches() {
        let nodes = ["", "", "", "", "one", "two"]
            .into_iter()
            .enumerate()
            .map(|(i, text)| crate::compiler::CompiledNode {
                depth: usize::from(i > 0),
                tag: if i == 0 { "Row" } else { "Box" },
                id: "".into(),
                src: "",
                text: text.into(),
                disabled: false,
                rules: vec![],
            })
            .collect();
        let ui = Ui::from_compiled_styled("", nodes, &[(2, "width:12px")]).unwrap();
        let styles = |i: usize| &ui.elements[i].style;
        assert!(Rc::ptr_eq(styles(1), styles(3)));
        assert!(!Rc::ptr_eq(styles(1), styles(2)));
        assert_eq!(ui.computed(2)["width"], "12px");
        assert!(!Rc::ptr_eq(styles(3), styles(4)));
        assert!(!Rc::ptr_eq(styles(4), styles(5)));
    }
    #[test]
    fn live_inheritance_and_relations() {
        let mut ui=Ui::parse("<Window id='root'><Card id='card'><Title id='title'/></Card><Text id='next'/></Window>",":root{--span:10px} Title{width:var(--span)} .large Title{height:33px} .large + Text {width:23px} Window:has(.large) {--span:40px}").unwrap();
        ui.try_layout(200., 200.).unwrap();
        assert_eq!(ui.get("title").unwrap().bounds.w, 10.);
        assert!(ui.set_class("card", "large"));
        ui.try_layout(200., 200.).unwrap();
        let r = ui.get("title").unwrap().bounds;
        assert_eq!((r.w, r.h), (40., 33.));
        assert_eq!(ui.get("next").unwrap().bounds.w, 23.);
        ui.set_variable("card", "--span", "25vw").unwrap();
        ui.try_layout(200., 200.).unwrap();
        assert_eq!(ui.get("title").unwrap().bounds.w, 50.);
        ui.try_layout(300., 200.).unwrap();
        assert_eq!(ui.get("title").unwrap().bounds.w, 75.);
        assert!(ui.remove_variable("card", "--span"));
        ui.set_class("card", "");
        ui.try_layout(300., 200.).unwrap();
        assert_eq!(ui.get("title").unwrap().bounds.w, 10.);
    }
    #[test]
    fn hover_focus_and_checked_descendants() {
        let mut ui=Ui::parse("<Window><Card class='card' id='card'><Button id='btn' class='item'><Title id='title'/></Button></Card></Window>","Card,Button{height:60px} Title{width:10px;height:10px} .card:hover Title{width:30px} .item:not(:disabled):hover{--size:20px} Button:checked Title{height:var(--size)} .card:focus-within{height:80px} Button:focus-visible{height:70px}").unwrap();
        ui.try_layout(200., 200.).unwrap();
        ui.pointer(3., 3., Pointer::Down);
        ui.set_checked("btn", true);
        ui.try_layout(200., 200.).unwrap();
        let r = ui.get("title").unwrap().bounds;
        assert_eq!((r.w, r.h), (30., 20.));
        assert_eq!(ui.get("card").unwrap().bounds.h, 80.);
        assert_eq!(ui.get("btn").unwrap().bounds.h, 60.);
        ui.focus_visible = true;
        ui.set_checked("btn", false);
        ui.pointer(5., 150., Pointer::Move);
        ui.try_layout(200., 200.).unwrap();
        assert_eq!(ui.get("btn").unwrap().bounds.h, 70.);
        assert_eq!(ui.get("title").unwrap().bounds.w, 10.);
    }
    #[test]
    fn inline_priority_and_removal() {
        let mut ui = Ui::parse(
            "<Window><X id='x' style='width:13px;height:17px'/></Window>",
            "#x{width:11px;height:14px!important}",
        )
        .unwrap();
        ui.try_layout(200., 200.).unwrap();
        let r = ui.get("x").unwrap().bounds;
        assert_eq!((r.w, r.h), (13., 14.));
        ui.set_inline_style("x", "height:18px!important").unwrap();
        ui.try_layout(200., 200.).unwrap();
        let r = ui.get("x").unwrap().bounds;
        assert_eq!((r.w, r.h), (11., 18.));
    }
}

#[cfg(test)]
#[test]
fn incremental_layout_preserves_animation_and_batch_membership() {
    let xml = format!(
        "<Root><Row><Box id='a'/>{}</Row><Text id='b'>ok</Text></Root>",
        "<Box/>".repeat(15)
    );
    let mut ui = Ui::parse(&xml, "Row{width:200px;height:10px}Box{width:10px;height:10px;background:red}.hidden{visibility:hidden}.moving{animation:m 1s infinite}@keyframes m{to{opacity:0}}").unwrap();
    ui.try_layout(300., 100.).unwrap();
    assert!(ui.groups[1]);
    ui.set_text("a", "label");
    ui.try_layout(300., 100.).unwrap();
    assert!(!ui.groups[1]);
    ui.set_text("a", "");
    ui.try_layout(300., 100.).unwrap();
    assert!(ui.groups[1]);
    ui.set_class("b", "moving");
    ui.try_layout(300., 100.).unwrap();
    assert_eq!(ui.active.len(), 1);
    ui.set_text("b", "edited");
    ui.try_layout(300., 100.).unwrap();
    assert_eq!(ui.active.len(), 1);
    ui.set_class("b", "");
    ui.try_layout(300., 100.).unwrap();
    assert!(ui.active.is_empty());
    ui.set_class("a", "hidden");
    ui.try_layout(300., 100.).unwrap();
    assert!(!ui.groups[1]);
}

#[test]
fn local_selector_scopes_cover_both_state_paths_and_nested_fallback() {
    let mut ui=Ui::parse("<Root><Row id='row'><Button id='a'/><Button id='b'/></Row><Row id='other'/></Root>","Row{height:50px}Button{width:20px;height:10px}Row:has(> .on){height:51px}.on + Button{width:26px}Button:focus-visible{height:15px}").unwrap();
    ui.try_layout(300., 300.).unwrap();
    assert!(!ui.sheet.scan_tree && ui.sheet.scan_ancestors && ui.sheet.scan_siblings);
    let mut events = super::events::Events::default();
    for (class, id, w, h) in [("on", "a", 26., 51.), ("", "b", 20., 50.)] {
        assert!(events.focus(&mut ui, id));
        ui.set_class("a", class);
        ui.try_layout(300., 300.).unwrap();
        assert_eq!(ui.get("row").unwrap().bounds.h, h);
        assert_eq!(ui.get("b").unwrap().bounds.w, w);
        for key in ["a", "b"] {
            assert_eq!(
                ui.get(key).unwrap().bounds.h,
                if id == key { 15. } else { 10. }
            );
        }
    }
    assert!(
        Ui::parse("<Root/>", "Row:has(+ Row) Button{width:2px}")
            .unwrap()
            .sheet
            .scan_tree
    );
}
