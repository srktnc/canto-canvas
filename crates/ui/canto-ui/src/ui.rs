pub mod animation;
mod cascade;
mod drive;
pub mod events;
pub mod text;
pub use cascade::LayoutStats;
mod cache;
mod software;
pub use cache::{Damage, SurfaceCache, SurfacePool, layout_documents, layout_previews};
#[cfg(feature = "desktop")]
mod access;
mod compiled;
mod picking;
mod projection;
mod rows;
use crate::{
    motion::{Motion, Visual},
    paint::{Canvas, Color, Paint, Rect},
    style::{Sheet, Style},
};
use femtovg::{LayerEffects, Transform2D};
use std::time::Duration;
#[cfg(not(target_arch = "wasm32"))]
use std::time::Instant;
use std::{
    collections::HashMap,
    rc::Rc,
    sync::atomic::{AtomicU64, Ordering},
};
#[cfg(target_arch = "wasm32")]
use web_time::Instant;
fn revision() -> u64 {
    static NEXT: AtomicU64 = AtomicU64::new(1);
    NEXT.fetch_add(1, Ordering::Relaxed)
}
#[derive(Debug, Default, Clone, Copy)]
pub struct SceneStats {
    pub sampled: usize,
    pub transforms: usize,
}
use taffy::prelude::{AvailableSpace, NodeId, Size, TaffyTree, length};

pub use canto_events::{Action, Pointer};
pub struct Element {
    pub tag: String,
    pub id: String,
    pub text: String,
    pub bounds: Rect,
    pub checked: bool,
    pub value: f32,
    parent: Option<usize>,
    dirty: bool,
    subtree_end: usize,
    children: Vec<usize>,
    content: Rect,
    scroll: (f32, f32),
    limit: (f32, f32),
    local_matrix: Transform2D,
    // Nearest scrolling ancestor, horizontal and vertical timelines.
    progress: [f32; 3],
    pub(crate) world: Transform2D,
    node: NodeId,
    style: Rc<Style>,
    rules: Vec<usize>,
    src: String,
    layout_motion: crate::motion::LayoutMotion,
    disabled: bool,
    visual: Visual,
    motion: Option<Motion>,
}
impl Element {
    /// Parent in the current elements() preorder stream. The root has no parent.
    pub fn parent_index(&self) -> Option<usize> {
        self.parent
    }
    fn scroll_progress(&self, mut progress: [f32; 3]) -> [f32; 3] {
        if self.limit.0 > 0. && self.style.layout.overflow.x == taffy::Overflow::Scroll {
            progress[1] = self.scroll.0 / self.limit.0;
            progress[0] = progress[1];
        }
        if self.limit.1 > 0. && self.style.layout.overflow.y == taffy::Overflow::Scroll {
            progress[2] = self.scroll.1 / self.limit.1;
            progress[0] = progress[2];
        }
        progress
    }
    fn batch_box(&self) -> Option<crate::paint::SolidBox> {
        if !self.children.is_empty()
            || self.motion.as_ref().and_then(Motion::paint).is_some()
            || !self.text.is_empty()
            || self.visual.opacity != 1.
            || self.style.hidden
            || self.style.layout.display == taffy::Display::None
            || matches!(
                self.tag.as_str(),
                "Canvas" | "Image" | "Viewport3D" | "Slider"
            )
        {
            return None;
        }
        if let Some(vector) = &self.style.vector {
            if self.visual.bg.a != 0. || !self.style.decoration.empty(self.bounds) {
                return None;
            }
            return vector.analytic(self.bounds, &self.tag);
        }
        self.style.decoration.solid_box(self.bounds, self.visual.bg)
    }
    fn local(&self, world: Transform2D, x: f32, y: f32) -> Option<(f32, f32)> {
        let [a, b, c, d, _, _] = world.0;
        ((a * d - b * c).abs() >= 1e-6).then(|| world.inverse().transform_point(x, y))
    }
}
struct ScrollTween {
    index: usize,
    from: (f32, f32),
    to: (f32, f32),
    start: Option<f64>,
}
pub struct Ui {
    scrolling: Option<ScrollTween>,
    tree: TaffyTree<usize>,
    index: HashMap<String, usize>,
    active: Vec<usize>,
    rebuild_groups: bool,
    has_flow_contexts: bool,
    groups: Vec<bool>,
    sparse_groups: HashMap<usize, Vec<usize>>,
    picking: picking::Picking,
    row_lists: std::collections::HashSet<usize>,
    revision: u64,
    pub(crate) layout_stamp: (u64, &'static str),
    stats: SceneStats,
    fonts: crate::typography::Fonts,
    paragraphs: HashMap<usize, text::Paragraph>,
    selection: Option<(usize, usize, usize)>,
    selecting: bool,
    sheet: Sheet,
    cascade: cascade::Cascade,
    focus_visible: bool,
    dark: bool,
    focus: Option<usize>,
    elements: Vec<Element>,
    size: Option<(f32, f32)>,
    text_viewport: Option<(f32, f32)>,
    hover: Option<usize>,
    pressed: Option<usize>,
    running: bool,
    epoch: Option<Instant>,
    animation_start: Option<f64>,
    playback: animation::Playback,
}
impl Ui {
    pub fn parse(xml: &str, css: &str) -> Result<Self, String> {
        Self::parse_with_filters(xml, css, "")
    }
    /// Resolve local CSS filter references against application-supplied SVG definitions.
    pub fn parse_with_filters(xml: &str, css: &str, svg: &str) -> Result<Self, String> {
        let doc = roxmltree::Document::parse(xml).map_err(|e| e.to_string())?;
        let mut sheet = Sheet::parse(css)?;
        sheet.filters = crate::visual::Filters::parse(svg)?;
        let mut ui = Self::empty(sheet, doc.descendants().filter(|n| n.is_element()).count());
        ui.build(doc.root_element(), None)?;
        ui.cascade.xml = true;
        ui.refresh_dynamic();
        Ok(ui)
    }
    // Generated pseudo-elements can still grow both stores beyond the
    // initial element count. Keep text and comment nodes out of the estimate.
    fn empty(sheet: Sheet, capacity: usize) -> Self {
        Self {
            scrolling: None,
            index: HashMap::new(),
            active: vec![],
            rebuild_groups: true,
            has_flow_contexts: false,
            groups: vec![],
            sparse_groups: HashMap::new(),
            picking: Default::default(),
            row_lists: Default::default(),
            revision: revision(),
            layout_stamp: (0, "pending"),
            stats: SceneStats::default(),
            tree: TaffyTree::with_capacity(capacity),
            fonts: Default::default(),
            paragraphs: HashMap::new(),
            selection: None,
            selecting: false,
            sheet,
            cascade: Default::default(),
            focus_visible: false,
            dark: true,
            focus: None,
            elements: Vec::with_capacity(capacity),
            size: None,
            text_viewport: None,
            hover: None,
            pressed: None,
            running: false,
            epoch: None,
            animation_start: Some(0.),
            playback: Default::default(),
        }
    }
    // Only direct children can affect their parent's box batch or row list.
    // Both optimizations require at least 16 children.
    fn affects_group(&self, index: usize) -> bool {
        let el = &self.elements[index];
        el.children.len() >= 16
            || el
                .parent
                .is_some_and(|p| self.elements[p].children.len() >= 16)
    }
    fn refresh_dynamic(&mut self) {
        self.rebuild_groups = false;
        self.picking.reset();
        self.playback.changed(&self.elements);
        self.active.clear();
        self.active.extend(
            self.elements
                .iter()
                .enumerate()
                .filter_map(|(i, e)| e.style.is_dynamic().then_some(i)),
        );
        self.groups.clear();
        self.sparse_groups.clear();
        // An incremental restyle can end eligibility. Refresh the previously
        // deferred matrices before falling back to per-row transforms.
        for i in self.row_lists.drain() {
            let end = self.elements[i].subtree_end;
            for row in &mut self.elements[i + 1..end] {
                row.dirty = true;
            }
        }
        for (i, e) in self.elements.iter().enumerate() {
            if e.children.len() >= 64 && self.ordered_rows(i) {
                self.row_lists.insert(i);
            }
            let mut slots = Vec::new();
            let eligible = e.children.len() >= 16
                && e.style.layout.overflow.x == taffy::Overflow::Visible
                && e.style.layout.overflow.y == taffy::Overflow::Visible
                && e.children.iter().enumerate().all(|(slot, &j)| {
                    let child = &self.elements[j];
                    if child.style.is_dynamic() {
                        // Bound the number of independent GPU writes. Depth
                        // sorting can change the meaning of a slot each frame.
                        if e.children.len() < 64 || e.style.preserve_depth || slots.len() == 4 {
                            return false;
                        }
                        slots.push(slot);
                    }
                    child.batch_box().is_some()
                        && child.style.layout.position != taffy::Position::Sticky
                });
            self.groups.push(eligible && slots.is_empty());
            if eligible && !slots.is_empty() {
                self.sparse_groups.insert(i, slots);
            }
        }
        self.revision = revision();
    }
    pub fn scene_stats(&self) -> SceneStats {
        self.stats
    }
    pub fn get(&self, id: &str) -> Option<&Element> {
        self.index.get(id).map(|&i| &self.elements[i])
    }
    fn build(
        &mut self,
        el: roxmltree::Node<'_, '_>,
        parent: Option<usize>,
    ) -> Result<NodeId, String> {
        let index = self.elements.len();
        self.retain_attributes(index, el)?;
        let before = self.sheet.generated(el, true)?;
        let after = self.sheet.generated(el, false)?;
        let text = el.text().unwrap_or("").trim();
        let split = (before.is_some() || after.is_some()) && !text.is_empty();
        let node = self.append_compiled(
            crate::compiler::CompiledNode {
                depth: 0,
                tag: el.tag_name().name(),
                id: el.attribute("id").unwrap_or("").into(),
                src: el.attribute("src").unwrap_or_default(),
                text: if split { String::new() } else { text.into() },
                disabled: el.has_attribute("disabled"),
                rules: self.sheet.matching(el),
            },
            parent,
        )?;
        if matches!(el.attribute("checked"), Some("true" | "checked" | "")) {
            self.elements[index].checked = true;
        }
        // Generate siblings without changing structural matches in the XML.
        let generated = |ui: &mut Self, tag: &str, (rules, text)| {
            ui.append_compiled(
                crate::compiler::CompiledNode {
                    depth: 0,
                    tag,
                    id: "".into(),
                    src: "",
                    text,
                    disabled: false,
                    rules,
                },
                Some(index),
            )
        };
        if let Some(content) = before {
            generated(self, "::before", content)?;
        }
        if split {
            generated(self, "::text", (Vec::new(), text.into()))?;
        }
        for child in el.children().filter(|c| c.is_element()) {
            self.build(child, Some(index))?;
        }
        if let Some(content) = after {
            generated(self, "::after", content)?;
        }
        self.elements[index].subtree_end = self.elements.len();
        Ok(node)
    }
    pub fn register_font(&mut self, family: &str, bytes: &[u8]) -> Result<(), String> {
        self.fonts.register(family, bytes)?;
        self.invalidate();
        Ok(())
    }
    fn invalidate(&mut self) {
        self.text_viewport = None;
        self.size = None;
        for el in &self.elements {
            self.tree.mark_dirty(el.node).unwrap();
        }
    }
    pub fn set_dark(&mut self, dark: bool) {
        if dark != self.dark {
            self.dark = dark;
            self.text_viewport = None;
            self.size = None;
        }
    }
    pub fn set_text(&mut self, id: &str, text: &str) -> bool {
        let Some(&index) = self.index.get(id) else {
            return false;
        };
        if self.cascade.xml && self.elements[index].text.is_empty() != text.is_empty() {
            self.request_rematch(index);
        }
        let el = &mut self.elements[index];
        if self.paragraphs.remove(&index).is_some() || el.text != text {
            self.revision = revision();
            el.dirty = true;
            text.clone_into(&mut el.text);
            let node = el.node;
            self.tree.mark_dirty(node).unwrap();
            if self.size.is_some() {
                self.text_viewport = self.size;
            }
            self.size = None;
            self.selection = None
        }
        true
    }
    pub fn layout(&mut self, w: f32, h: f32) {
        if let Err(e) = self.try_layout(w, h) {
            eprintln!("layout: {e}")
        }
    }
    pub fn try_layout(&mut self, w: f32, h: f32) -> Result<(), String> {
        self.match_changes();
        let restyle = !self.cascade.dirty.is_empty();
        if !restyle && self.size == Some((w, h)) {
            return Ok(());
        }
        self.cascade.stats = LayoutStats::default();
        // Stable viewports reuse Taffy's caches and unaffected world matrices.
        let text_only = self.text_viewport.take() == Some((w, h)) && !restyle;
        self.layout_stamp = (
            revision(),
            if text_only {
                "text"
            } else if restyle {
                "style"
            } else if self.size.is_some() {
                "viewport"
            } else {
                "full"
            },
        );
        let local = restyle && self.size == Some((w, h)) && !self.sheet.parent_dependent;
        let changes = if local {
            self.resolve_changes(w, h, 0)?
        } else {
            Default::default()
        };
        if (text_only && !self.sheet.parent_dependent)
            || (local && !changes.reorder && !self.elements[0].dirty && !self.sheet.depth_order)
        {
            if text_only || changes.measure {
                self.measure_layout(w, h, true);
            }
            self.cascade.dirty.clear();
            if self.rebuild_groups {
                self.refresh_dynamic();
            } else {
                // Picking and retained draw buffers can change even when group
                // membership and animation clocks are unaffected.
                self.picking.reset();
                self.revision = revision();
            }
            self.size = Some((w, h));
            let mut start = 0;
            while start < self.elements.len() {
                if self.elements[start].dirty {
                    let end = self.elements[start].subtree_end;
                    self.refresh_range(start..end, None);
                    start = end;
                } else {
                    start += 1;
                }
            }
            return Ok(());
        }
        // All fixed declarations were resolved when the tree was built.
        // Percentage dimensions without math are handled directly by Taffy.
        if local || (!restyle && !self.sheet.responsive && !self.sheet.parent_dependent) {
            self.measure_layout(w, h, false);
        } else {
            for pass in 0..=usize::from(self.sheet.parent_dependent) {
                self.resolve_changes(w, h, pass)?;
                self.measure_layout(w, h, false);
            }
        }
        if !self.cascade.dirty.is_empty()
            || self.size.is_none()
            || self.sheet.responsive
            || self.sheet.parent_dependent
        {
            for i in 0..self.elements.len() {
                let (prev, rest) = self.elements.split_at_mut(i + 1);
                prev[i]
                    .children
                    .sort_by_key(|j| (rest[*j - i - 1].style.z, rest[*j - i - 1].style.order, *j));
            }
        }
        self.cascade.dirty.clear();
        self.refresh_dynamic();
        self.size = Some((w, h));
        self.update_transforms();
        Ok(())
    }
    fn measure_layout(&mut self, w: f32, h: f32, text_only: bool) {
        if !text_only {
            for p in self.paragraphs.values() {
                p.invalidate();
            }
            // Keep tree indices stable for DOM selectors. Only reorder Taffy's layout inputs.
            if !self.cascade.dirty.is_empty()
                || self.size.is_none()
                || self.sheet.responsive
                || self.sheet.parent_dependent
            {
                for el in &self.elements {
                    if el.children.len() < 2 {
                        continue;
                    }
                    let mut nodes = el.children.clone();
                    nodes.sort_by_key(|i| (self.elements[*i].style.order, *i));
                    let ordered: Vec<_> = nodes.iter().map(|i| self.elements[*i].node).collect();
                    if self.tree.children(el.node).unwrap() != ordered {
                        self.tree.set_children(el.node, &ordered).unwrap()
                    }
                }
            }
            let root = &self.elements[0];
            let mut style = root.style.layout.clone();
            style.size = Size {
                width: length(w),
                height: length(h),
            };
            self.tree.set_style(root.node, style).unwrap();
        }
        // Formatting contexts depend on styles and tree structure, never
        // on the replacement text. Recheck on restyle or a full layout.
        if text_only && self.cascade.dirty.is_empty() && !self.has_flow_contexts {
            self.compute_tracks(w, h);
        } else {
            self.measure_flow(w, h);
        }
        // Preorder ensures the parent's absolute origin is already known.
        for i in 0..self.elements.len() {
            let el = &self.elements[i];
            let p = el
                .parent
                .map(|j| self.elements[j].bounds)
                .unwrap_or_default();
            let l = self.tree.layout(el.node).unwrap();
            let old = (el.bounds, el.limit);
            self.elements[i].bounds = Rect::new(
                p.x + l.location.x,
                p.y + l.location.y,
                l.size.width,
                l.size.height,
            );
            let e = &mut self.elements[i];
            e.limit = (l.scroll_width(), l.scroll_height());
            let r = old.0;
            e.dirty |= text_only
                && ((r.x, r.y, r.w, r.h, old.1)
                    != (e.bounds.x, e.bounds.y, e.bounds.w, e.bounds.h, e.limit));
            if text_only && e.dirty && !self.rebuild_groups {
                self.rebuild_groups = self.affects_group(i);
            }
            let e = &mut self.elements[i];
            e.scroll.0 = e.scroll.0.min(e.limit.0);
            e.scroll.1 = e.scroll.1.min(e.limit.1);
            let r = self.elements[i].bounds;
            let left = l.padding.left + l.border.left;
            let top = l.padding.top + l.border.top;
            self.elements[i].content = Rect::new(
                r.x + left,
                r.y + top,
                (r.w - left - l.padding.right - l.border.right).max(0.),
                (r.h - top - l.padding.bottom - l.border.bottom).max(0.),
            );
        }
    }
    fn measure_flow(&mut self, w: f32, h: f32) {
        use taffy::Display;
        // Collect formatting contexts in preorder. Siblings share a measurement
        // pass. Descendant grids and columns need their parent's final width.
        let mut levels: Vec<Vec<usize>> = Vec::new();
        let mut ancestors = Vec::new();
        for (index, el) in self.elements.iter().enumerate() {
            let flow = el.style.flow;
            let active = match el.style.layout.display {
                Display::Block => flow.columns.active() || flow.table.is_table(),
                Display::Grid => el.children.iter().any(|i| {
                    let child = &self.elements[*i].style;
                    child.layout.display == Display::Grid
                        && !child.layout.position.is_out_of_flow()
                        && (child.flow.subgrid_rows || child.flow.subgrid_columns)
                }),
                _ => false,
            };
            if !active || el.children.is_empty() {
                continue;
            }
            while ancestors.last().is_some_and(|end| *end <= index) {
                ancestors.pop();
            }
            let depth = ancestors.len();
            if levels.len() == depth {
                levels.push(Vec::new());
            }
            levels[depth].push(index);
            ancestors.push(el.subtree_end);
        }
        self.has_flow_contexts = !levels.is_empty();
        self.compute_tracks(w, h);
        let mut layouts = Vec::new();
        let mut restore = Vec::new();
        for level in levels {
            let mut adjusted = false;
            for &index in &level {
                let el = &self.elements[index];
                if el.style.layout.display == Display::Grid
                    && let Some(style) = crate::layout::intrinsic_tracks(&self.tree, el.node, |i| {
                        self.elements[i].style.flow
                    })
                {
                    self.tree.set_style(el.node, style).unwrap();
                    restore.push(el.node);
                    adjusted = true;
                }
            }
            if adjusted {
                self.compute_tracks(w, h);
            }
            let mut columns = Vec::new();
            for index in level {
                let el = &self.elements[index];
                let container = el.node;
                if el.style.flow.table.is_table() {
                    let mut spans = std::collections::HashMap::new();
                    for &row in &el.children {
                        for &cell in &self.elements[row].children {
                            let span = |key| {
                                self.attribute(cell, key)
                                    .and_then(|s| s.parse::<usize>().ok())
                                    .unwrap_or(1)
                            };
                            let pair = (span("colspan"), span("rowspan"));
                            if pair != (1, 1) {
                                spans.insert(cell, pair);
                            }
                        }
                    }
                    crate::layout::arrange_spans(
                        &mut self.tree,
                        container,
                        el.style.flow.table,
                        &mut restore,
                        |i| {
                            let (cols, rows) = spans.get(&i).copied().unwrap_or((1, 1));
                            (self.elements[i].style.flow.table.is_caption(), cols, rows)
                        },
                    );
                } else if el.style.layout.display == Display::Block {
                    let block = crate::layout::ColumnLayout::prepare(
                        &mut self.tree,
                        container,
                        el.style.flow,
                        el.style.size,
                        |child| self.elements[child].style.flow.columns,
                    );
                    restore.extend(block.nodes());
                    columns.push(block);
                } else {
                    // DetailedGridInfo lists in-flow items in Taffy's order,
                    // independent of DOM order and hit testing.
                    let mut item = 0;
                    for node in self.tree.children(container).unwrap() {
                        let child = &self.elements[*self.tree.get_node_context(node).unwrap()];
                        let s = &child.style.layout;
                        if s.display == Display::None || s.position.is_out_of_flow() {
                            continue;
                        }
                        let flow = child.style.flow;
                        if s.display == Display::Grid
                            && (flow.subgrid_columns || flow.subgrid_rows)
                            && let Some(style) = crate::layout::resolve_subgrid(
                                &self.tree, container, node, item, flow,
                            )
                        {
                            restore.push(node);
                            self.tree.set_style(node, style).unwrap();
                        }
                        item += 1;
                    }
                }
            }
            if !columns.is_empty() {
                layouts.push(columns);
            }
            self.compute_tracks(w, h);
        }
        // Balance nested column heights from the inside out.
        for level in layouts.iter_mut().rev() {
            for columns in level {
                columns.arrange(&mut self.tree);
            }
            self.compute_tracks(w, h);
        }
        // Restore authored inputs for future restyles. Taffy keeps the computed boxes.
        for node in restore {
            let index = *self.tree.get_node_context(node).unwrap();
            let mut style = self.elements[index].style.layout.clone();
            if index == 0 {
                style.size = Size {
                    width: length(w),
                    height: length(h),
                };
            }
            self.tree.set_style(node, style).unwrap();
        }
    }
    fn compute_tracks(&mut self, w: f32, h: f32) {
        let root = &self.elements[0];
        self.cascade.stats.layout_passes += 1;
        self.tree
            .compute_layout_with_measure(
                root.node,
                Size {
                    width: AvailableSpace::Definite(w),
                    height: AvailableSpace::Definite(h),
                },
                |inputs, _, index, style| {
                    self.cascade.stats.leaves_measured += 1;
                    let index = *index.unwrap();
                    let el = &self.elements[index];
                    taffy::compute_leaf_layout(
                        inputs,
                        style,
                        |_, _| 0.,
                        |known, space| {
                            let max = known.width.or(match space.width {
                                AvailableSpace::Definite(n) => Some(n),
                                AvailableSpace::MinContent => Some(0.),
                                _ => None,
                            });
                            let s = &el.style;
                            let (width, height) = if let Some(p) =
                                self.paragraphs.get(&index).filter(|p| p.text() == el.text)
                            {
                                p.measure(&self.fonts, s, max)
                            } else if s.text.sideways() {
                                let limit = known.height.or(match space.height {
                                    AvailableSpace::Definite(n) => Some(n),
                                    AvailableSpace::MinContent => Some(0.),
                                    _ => None,
                                });
                                let (inline, block) = s.text.layout_measure(
                                    &self.fonts,
                                    &el.text,
                                    s.size,
                                    s.weight,
                                    limit,
                                    known.height.is_none()
                                        && matches!(space.height, AvailableSpace::MinContent),
                                );
                                (block, inline)
                            } else {
                                s.text.layout_measure(
                                    &self.fonts,
                                    &el.text,
                                    s.size,
                                    s.weight,
                                    max,
                                    known.width.is_none()
                                        && matches!(space.width, AvailableSpace::MinContent),
                                )
                            };
                            Size { width, height }
                        },
                    )
                },
            )
            .unwrap();
    }
    fn update_transforms(&mut self) {
        self.refresh_range(0..self.elements.len(), None)
    }
    fn refresh_range(&mut self, range: std::ops::Range<usize>, sorted_parent: Option<usize>) {
        self.sort_depth(range.clone(), sorted_parent);
        self.stats.transforms += range.len();
        for i in range {
            let (before, current) = self.elements.split_at_mut(i);
            let el = &mut current[0];
            let mut m = el.visual.matrix(el.bounds);
            let mut world = Transform2D::identity();
            if let Some(parent) = el.parent {
                let p = &before[parent];
                m = p.project_child(el, m);
                world = p.world;
                let (mut dx, mut dy) = (-p.scroll.0, -p.scroll.1);
                let style = &el.style.layout;
                if style.position == taffy::Position::Fixed {
                    // The immediate scroll is not yet in world. Cancel earlier
                    // offsets until another fixed or transformed container.
                    dx = 0.;
                    dy = 0.;
                    let mut cursor = p;
                    while cursor.style.layout.position != taffy::Position::Fixed
                        && cursor.visual.same_geometry(&Visual::default())
                        && let Some(next) = cursor.parent
                    {
                        cursor = &before[next];
                        dx += cursor.scroll.0;
                        dy += cursor.scroll.1;
                    }
                }
                if style.position == taffy::Position::Sticky {
                    // Follow layout wrappers to the scrollport. Express its
                    // edges in the same unscrolled coordinates as the child.
                    let mut port = p;
                    while port.style.layout.overflow.x == taffy::Overflow::Visible
                        && port.style.layout.overflow.y == taffy::Overflow::Visible
                        && port.style.layout.position != taffy::Position::Fixed
                        && port.visual.same_geometry(&Visual::default())
                        && let Some(next) = port.parent
                    {
                        port = &before[next];
                    }
                    let mut b = port.bounds;
                    let nested = !std::ptr::eq(p, port);
                    if nested {
                        b.x += port.scroll.0;
                        b.y += port.scroll.1;
                    }
                    let r = el.bounds;
                    let off = style.inset;
                    if let Some(top) = off.top.resolve_to_option(b.h, |_, _| 0.) {
                        dy = dy.max(b.y + top - r.y)
                    }
                    if let Some(left) = off.left.resolve_to_option(b.w, |_, _| 0.) {
                        dx = dx.max(b.x + left - r.x)
                    }
                    if let Some(bottom) = off.bottom.resolve_to_option(b.h, |_, _| 0.) {
                        dy = dy.min(b.y + b.h - bottom - r.y - r.h)
                    }
                    if let Some(right) = off.right.resolve_to_option(b.w, |_, _| 0.) {
                        dx = dx.min(b.x + b.w - right - r.x - r.w)
                    }
                    if nested {
                        let parent = p.bounds;
                        if dx != 0. {
                            dx = dx.min(parent.x + parent.w - r.x - r.w).max(parent.x - r.x);
                        }
                        if dy != 0. {
                            dy = dy.min(parent.y + parent.h - r.y - r.h).max(parent.y - r.y);
                        }
                    }
                }
                m.translate(dx, dy);
                el.progress = p.scroll_progress(p.progress);
            }
            el.dirty = false;
            el.local_matrix = m;
            el.world = m * world;
        }
    }
    /// Positive deltas move toward later content. Bubble past a container at its limit.
    pub fn scroll(&mut self, x: f32, y: f32, dx: f32, dy: f32) -> bool {
        let mut at = self.inspect_at(x, y);
        while let Some(i) = at {
            let el = &self.elements[i];
            let overflow = el.style.layout.overflow;
            let old = self
                .scrolling
                .as_ref()
                .filter(|t| t.index == i)
                .map_or(el.scroll, |t| t.to);
            let mut next = old;
            if overflow.x == taffy::Overflow::Scroll {
                next.0 = (next.0 + dx).clamp(0., el.limit.0);
            }
            if overflow.y == taffy::Overflow::Scroll {
                next.1 = (next.1 + dy).clamp(0., el.limit.1);
            }
            next = el.style.snap(
                el.bounds,
                old,
                next,
                el.limit,
                el.children
                    .iter()
                    .map(|&j| (self.elements[j].style.as_ref(), self.elements[j].bounds)),
            );
            if next != old {
                self.revision = revision();
                if el.style.smooth {
                    self.scrolling = Some(ScrollTween {
                        index: i,
                        from: el.scroll,
                        to: next,
                        start: None,
                    });
                    self.running = true;
                } else {
                    self.elements[i].scroll = next;
                    if !self.row_lists.contains(&i) {
                        self.update_transforms();
                    }
                    self.pointer(x, y, Pointer::Move);
                }
                return true;
            }
            if (dx != 0. && el.style.contain[0] && overflow.x == taffy::Overflow::Scroll)
                || (dy != 0. && el.style.contain[1] && overflow.y == taffy::Overflow::Scroll)
            {
                return false;
            }
            at = el.parent;
        }
        false
    }
    // Static leaves keep their parent's transform separate on the GPU.
    // Resolve that same transform lazily for picking and inspection.
    pub(crate) fn world(&self, index: usize) -> Transform2D {
        let e = &self.elements[index];
        if let Some(p) = e.parent {
            if self.groups[p] {
                return e.local_matrix * self.elements[p].world;
            }
            if !self.row_lists.is_empty() && self.row_lists.contains(&p) {
                return self.row_translation(p) * self.elements[p].world;
            }
        }
        e.world
    }
    pub fn inspect_at(&self, x: f32, y: f32) -> Option<usize> {
        self.hit(0, x, y, |_| true)
    }
    pub fn computed(&self, index: usize) -> &std::collections::HashMap<String, String> {
        &self.elements[index].style.computed
    }
    pub fn motion_info(&self, index: usize) -> String {
        let el = &self.elements[index];
        let (x, y) = el.bounds.center();
        let (u, v) = self.world(index).transform_point(x, y);
        format!(
            "Opacity {:.2}   Δx {:.1}   Δy {:.1}",
            el.visual.opacity,
            u - x,
            v - y
        )
    }
    pub fn get_mut(&mut self, id: &str) -> Option<&mut Element> {
        let i = *self.index.get(id)?;
        if self.sheet.live {
            self.request_rematch(i);
        }
        self.revision = revision();
        self.rebuild_groups = true;
        self.picking.invalidate(self.elements[i].parent);
        if let Some(p) = self.elements[i].parent
            && self.row_lists.remove(&p)
        {
            self.refresh_range(p + 1..self.elements[p].subtree_end, None);
        }
        self.elements[i].dirty = true;
        Some(&mut self.elements[i])
    }
    pub fn cursor_at(&self, x: f32, y: f32) -> winit::window::CursorIcon {
        use winit::window::CursorIcon;
        self.inspect_at(x, y)
            .and_then(|i| self.elements[i].style.cursor)
            .unwrap_or(if self.hovering() {
                CursorIcon::Pointer
            } else {
                CursorIcon::Default
            })
    }
    pub fn hovering(&self) -> bool {
        self.hover.is_some()
    }
    pub fn cancel(&mut self) {
        self.pressed = None;
        self.hover = None;
        self.cascade.hovered = None;
        self.selecting = false;
    }
    fn hit(&self, i: usize, x: f32, y: f32, accept: fn(&Element) -> bool) -> Option<usize> {
        let el = &self.elements[i];
        if el.style.hidden || el.style.layout.display == taffy::Display::None {
            return None;
        }
        let (a, b) = el.local(self.world(i), x, y)?;
        let r = el.bounds;
        let clip = el.style.layout.overflow;
        if (clip.x != taffy::Overflow::Visible && (a < r.x || a >= r.x + r.w))
            || (clip.y != taffy::Overflow::Visible && (b < r.y || b >= r.y + r.h))
        {
            return None;
        }
        if !el.children.is_empty()
            && let Some(j) = self.hit_children(i, x, y, accept)
        {
            return Some(j);
        }
        (a >= r.x
            && b >= r.y
            && a < r.x + r.w
            && b < r.y + r.h
            && !el.style.passthrough
            && accept(el))
        .then_some(i)
    }
    fn text_index(&self, i: usize, x: f32, y: f32) -> usize {
        let el = &self.elements[i];
        let (x, y) = el.local(self.world(i), x, y).unwrap_or_default();
        if let Some(p) = self.paragraphs.get(&i).filter(|p| p.text() == el.text) {
            return p.hit(&self.fonts, &el.style, el.content, x, y).0;
        }
        el.style
            .text
            .index_at(&self.fonts, el.content, &el.text, &el.style, x, y)
    }
    pub fn selected_text(&self) -> Option<&str> {
        let (i, a, b) = self.selection?;
        self.elements[i].text.get(a.min(b)..a.max(b))
    }
    pub fn pointer(&mut self, x: f32, y: f32, phase: Pointer) -> Option<Action> {
        if self.sheet.live {
            self.cascade.hovered = self.hit(0, x, y, |el| !el.disabled);
        }
        self.hover = self.hit(0, x, y, |el| {
            !el.disabled && matches!(el.tag.as_str(), "Button" | "Slider")
        });
        if phase == Pointer::Down {
            self.selection = None;
            self.revision = revision();
            self.selecting = false;
            if self.hover.is_none()
                && let Some(i) = self.hit(0, x, y, |el| {
                    !el.text.is_empty() && el.style.text.selectable
                })
            {
                let n = self.text_index(i, x, y);
                self.selection = Some((i, n, n));
                self.selecting = true
            }
        } else if self.selecting
            && let Some((i, start, _)) = self.selection
        {
            self.revision = revision();
            self.selection = Some((i, start, self.text_index(i, x, y)));
            if phase == Pointer::Up {
                self.selecting = false
            }
        }
        if phase == Pointer::Down {
            self.focus_visible = false;
            self.pressed = self.hover;
            self.focus = self.hover;
        }
        let index = self.pressed?;
        if phase == Pointer::Up {
            self.pressed = None;
        }
        let world = self.world(index);
        let el = &mut self.elements[index];
        if el.tag == "Slider" {
            let (x, _) = el.local(world, x, y)?;
            el.value = ((x - el.bounds.x - 7.) / (el.bounds.w - 14.).max(1.)).clamp(0., 1.);
            return Some(Action::Slide(el.id.clone(), el.value));
        }
        (phase == Pointer::Up && self.hover == Some(index)).then(|| Action::Click(el.id.clone()))
    }
    pub fn elements(&self) -> &[Element] {
        &self.elements
    }
    /// Whether to request another frame after drawing the UI.
    pub fn animating(&self) -> bool {
        self.running
    }
    fn update(&mut self, now: f64) {
        self.sync_cascade();
        let elapsed = (now - *self.animation_start.get_or_insert(now)).max(0.);
        self.running = false;
        self.stats = SceneStats {
            sampled: self.active.len(),
            transforms: 0,
        };
        if let Some(t) = &mut self.scrolling {
            let u = if self.playback.reduced {
                1.
            } else {
                ((now - *t.start.get_or_insert(now)) / 0.22).clamp(0., 1.) as f32
            };
            let progress = 1. - (1. - u).powi(3);
            let index = t.index;
            let el = &mut self.elements[index];
            el.scroll = (
                (t.from.0 + (t.to.0 - t.from.0) * progress).clamp(0., el.limit.0),
                (t.from.1 + (t.to.1 - t.from.1) * progress).clamp(0., el.limit.1),
            );
            self.revision = revision();
            self.running = u < 1.;
            if !self.running {
                self.scrolling = None
            }
            if !self.row_lists.contains(&index) {
                self.update_transforms();
            }
        }
        let root_scroll = self.elements[0].scroll_progress([0.; 3]);
        for (at, &i) in self.active.iter().enumerate() {
            if let Some(j) = self.playback.source(at, i) {
                let next = self.elements[j].visual;
                let el = &mut self.elements[i];
                el.dirty |= !el.visual.same_geometry(&next);
                el.visual = next;
                continue;
            }
            let el = &mut self.elements[i];
            let old = el.visual;
            let s = &el.style;
            let mut target = s.base;
            if self.hover == Some(i) {
                s.hover.apply(&mut target)
            }
            if self.focus == Some(i) {
                s.focus.apply(&mut target)
            }
            if el.checked {
                s.checked.apply(&mut target)
            }
            if self.pressed == Some(i) {
                s.active.apply(&mut target)
            }
            if self.playback.reduced {
                el.motion = Some(Motion::new(target));
                el.layout_motion = Default::default();
                el.visual = target;
            } else {
                let motion = el.motion.get_or_insert_with(|| Motion::new(target));
                el.visual = motion.update(target, &s.transitions, now, &mut self.running);
                motion.paint_at(s, now, &mut self.running);
                motion.size_at(el.bounds, s, now, &mut el.visual, &mut self.running);
            }
            self.playback
                .sample(i, el, elapsed, root_scroll, &mut self.running);
            el.style.path.apply(&mut el.visual);
            if !self.playback.reduced {
                el.layout_motion.apply(
                    el.bounds,
                    el.style.layout_transition,
                    now,
                    &mut el.visual,
                    &mut self.running,
                );
            }
            el.dirty |= !old.same_geometry(&el.visual);
        }
        self.playback.group_clocks(&self.active, &self.elements);
        self.playback.has_frame = true;
        // Nodes are stored in preorder. A dirty ancestor already covers its
        // descendants. No work is required for clean sibling subtrees.
        // All visual values have already been sampled. Siblings share one
        // depth order even if static leaves separate the dirty ranges.
        let mut sorted_parent = None;
        for j in 0..self.active.len() {
            let i = self.active[j];
            if self.elements[i].dirty {
                let end = if self.groups[i] {
                    i + 1
                } else {
                    self.elements[i].subtree_end
                };
                self.refresh_range(i..end, sorted_parent);
                sorted_parent = self.elements[i].parent;
            }
        }
    }
    pub fn draw(&mut self, c: &mut Canvas, custom: impl FnMut(&mut Canvas, &Element)) {
        let now = Instant::now();
        let elapsed = now - *self.epoch.get_or_insert(now);
        self.draw_at(c, elapsed, custom);
    }
    /// Supply nondecreasing time since the first frame for deterministic rendering.
    pub fn draw_at(
        &mut self,
        c: &mut Canvas,
        elapsed: Duration,
        mut custom: impl FnMut(&mut Canvas, &Element),
    ) {
        self.update(elapsed.as_secs_f64());
        self.draw_node(0, c, &mut custom, c.can_batch());
        c.finish_replays();
    }
    // Overflow may spill into the viewport. Only skip a subtree when
    // both axes are clipped and it has no ancestor-independent effects.
    fn offscreen(&self, index: usize) -> bool {
        let el = &self.elements[index];
        let clip = el.style.layout.overflow;
        if clip.x == taffy::Overflow::Visible || clip.y == taffy::Overflow::Visible {
            return false;
        }
        let Some((w, h)) = self.size else {
            return false;
        };
        let r = el.bounds;
        let (cx, cy) = r.center();
        let world = self.world(index);
        let (x, y) = world.transform_point(cx, cy);
        let [a, b, c, d, _, _] = world.0;
        let hw = (a.abs() * r.w + c.abs() * r.h) * 0.5;
        let hh = (b.abs() * r.w + d.abs() * r.h) * 0.5;
        x + hw <= 0. || y + hh <= 0. || x - hw >= w || y - hh >= h
    }
    fn draw_cached(&self, index: usize, c: &mut Canvas) -> bool {
        let el = &self.elements[index];
        let children = &el.children;
        let slots = if self.groups[index] {
            &[][..]
        } else if let Some(slots) = self.sparse_groups.get(&index) {
            slots.as_slice()
        } else {
            return false;
        };
        let [1., 0., 0., 1., x, y] = el.world.0 else {
            return false;
        };
        c.retained_group(
            (self.revision, index),
            children.len(),
            [x, y],
            |canvas, reused| {
                if !reused
                    && !children.iter().all(|&i| {
                        let item = &self.elements[i];
                        item.batch_box()
                            .is_some_and(|shape| canvas.push_box(shape, item.local_matrix))
                    })
                {
                    return false;
                }
                slots.iter().all(|&slot| {
                    let item = &self.elements[children[slot]];
                    item.batch_box()
                        .is_some_and(|shape| canvas.patch_box(slot, shape, item.local_matrix))
                })
            },
        )
    }
    fn draw_children(
        &self,
        index: usize,
        c: &mut Canvas,
        custom: &mut impl FnMut(&mut Canvas, &Element),
        batch: bool,
    ) {
        let el = &self.elements[index];
        let s = &el.style;
        let clip = s.layout.overflow;
        // Only adjacent leaves may be combined. Render everything before
        // and after the run in order, without flattening a captured layer.
        let batch = batch
            && el.visual.opacity == 1.
            && !s.decoration.isolates()
            && clip.x == taffy::Overflow::Visible
            && clip.y == taffy::Overflow::Visible;
        let mut children = if clip.y == taffy::Overflow::Scroll
            && self.size.is_some()
            && self.row_lists.contains(&index)
        {
            self.visible_rows(index, c)
        } else {
            el.children.as_slice()
        };
        if batch && self.draw_cached(index, c) {
            return;
        }
        while let Some((&first, rest)) = children.split_first() {
            if batch && children.len() >= 16 {
                let count = children
                    .iter()
                    .take_while(|&&i| {
                        let child = &self.elements[i];
                        child
                            .batch_box()
                            .is_some_and(|shape| c.push_box(shape, self.world(i)))
                    })
                    .count();
                if count != 0 {
                    if !c.submit_boxes() {
                        for &i in &children[..count] {
                            self.draw_node(i, c, custom, false);
                        }
                    }
                    children = &children[count..];
                    continue;
                }
            }
            self.draw_node(first, c, custom, batch);
            children = rest;
        }
    }
    fn draw_node(
        &self,
        index: usize,
        c: &mut Canvas,
        custom: &mut impl FnMut(&mut Canvas, &Element),
        batch: bool,
    ) {
        let el = &self.elements[index];
        let s = &el.style;
        let r = el.bounds;
        if s.hidden
            || s.layout.display == taffy::Display::None
            || el.visual.opacity <= 0.
            || el.visual.transform.scale == 0.
        {
            return;
        }
        let sample = el.motion.as_ref().and_then(Motion::paint);
        if batch
            && sample.is_none()
            && el.visual.bg.a == 0.
            && el.text.is_empty()
            && el.visual.opacity == 1.
            && !matches!(
                el.tag.as_str(),
                "Canvas" | "Image" | "Viewport3D" | "Slider"
            )
            && s.layout.overflow.x == taffy::Overflow::Visible
            && s.layout.overflow.y == taffy::Overflow::Visible
            && s.vector.is_none()
            && s.decoration.empty(r)
            && (el.local_matrix == Transform2D::identity()
                || self.groups[index] && self.draw_cached(index, c))
        {
            if el.local_matrix == Transform2D::identity() {
                self.draw_children(index, c, custom, batch);
            }
            return;
        }
        c.finish_replays();
        c.vg.save();
        let local = if let Some(p) = el.parent
            && !self.row_lists.is_empty()
            && self.row_lists.contains(&p)
        {
            self.row_translation(p)
        } else {
            el.local_matrix
        };
        c.vg.set_transform(&local);
        s.decoration.begin(c, r);
        if el.visual.opacity < 1. {
            let _ =
                c.vg.begin_layer(&LayerEffects::new().with_opacity(el.visual.opacity));
        }
        let hover = Some(index) == self.hover;
        s.decoration.paint(c, r, el.visual.bg, sample);
        let clip = el.style.layout.overflow;
        if clip.x != taffy::Overflow::Visible || clip.y != taffy::Overflow::Visible {
            let (w, h) = self.size.unwrap_or((r.w, r.h));
            let (x, width) = if clip.x == taffy::Overflow::Visible {
                (-w, w * 3.)
            } else {
                (r.x, r.w)
            };
            let (y, height) = if clip.y == taffy::Overflow::Visible {
                (-h, h * 3.)
            } else {
                (r.y, r.h)
            };
            c.vg.intersect_scissor(x, y, width, height);
        }
        if self.offscreen(index) {
            if el.visual.opacity < 1. {
                c.vg.end_layer();
            }
            s.decoration.end(c, r);
            c.vg.restore();
            return;
        }
        if let Some(shape) = &s.vector {
            shape.paint(c, r, &el.tag, self.world(index).average_scale())
        }
        if matches!(el.tag.as_str(), "Image" | "Viewport3D") {
            s.decoration.image(c, r, &el.src);
        }
        if !el.text.is_empty() {
            let selection = self
                .selection
                .filter(|(i, _, _)| *i == index)
                .map(|(_, a, b)| a.min(b)..a.max(b));
            if let Some(p) = self.paragraphs.get(&index).filter(|p| p.text() == el.text) {
                p.draw(&self.fonts, c, el.content, s, selection);
            } else {
                s.text.draw(
                    &self.fonts,
                    c,
                    el.content,
                    &el.text,
                    (s, sample.map_or(s.color, |v| v.ink)),
                    selection,
                );
            }
        }
        if el.tag == "Slider" {
            let (x, y) = (r.x + 7., r.center().1);
            let width = (r.w - 14.).max(0.);
            let fill = width * el.value.clamp(0., 1.);
            c.rect(
                Rect::new(x, y - 2., width, 4.),
                2.,
                &Paint::color(Color::hex("353541")),
            );
            if fill > 0. {
                c.rect(
                    Rect::new(x, y - 2., fill, 4.),
                    2.,
                    &Paint::color(s.accent.unwrap_or(s.color)),
                );
            }
            c.dot(x + fill, y, if hover { 7. } else { 5.5 }, Color::white());
        }
        if el.tag == "Canvas" {
            c.vg.save();
            custom(c, el);
            c.vg.restore();
        }
        self.draw_children(index, c, custom, batch);
        if el.visual.opacity < 1. {
            c.vg.end_layer();
        }
        s.decoration.end(c, r);
        c.vg.restore();
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    #[ignore = "requires a GPU"]
    fn sparse_updates_match_full_rebuilds_through_fallback_and_resize() {
        use crate::{shader::Viewport3D, window::Gpu};
        let (gpu, _) = Gpu::new(&wgpu::Instance::default(), None);
        let mut canvas = Canvas::new(&gpu);
        let target = Viewport3D::new(&gpu, &mut canvas, "sparse", [512, 128]).unwrap();
        let xml = format!(
            "<Row><Box class='move'/>{}<Box class='paint'/></Row>",
            "<Box/>".repeat(62)
        );
        let css="Row{flex-direction:row} Box{width:4px;height:10px;background:red}
            .move{animation:slide 1s linear forwards}
            .paint{animation:tint 1s linear forwards}
            @keyframes slide{from{transform:translateY(0)}to{transform:translateY(20px)}}
            @keyframes tint{from{background:red}50%{background:blue;opacity:0.4}to{background:green;opacity:1}}";
        let mut ui = Ui::parse(&xml, css).unwrap();
        let mut reference = Ui::parse(&xml, css).unwrap();
        for (ms, scale) in [
            (0, 1.),
            (250, 1.),
            (500, 1.),
            (1000, 1.),
            (1100, 1.),
            (1200, 2.),
            (1300, 2.),
        ] {
            let time = Duration::from_millis(ms);
            let mut render = |view: &mut Ui, full: bool| {
                view.try_layout(512. / scale, 128. / scale).unwrap();
                if full {
                    view.sparse_groups.clear();
                }
                canvas.frame(&gpu, target.texture(), scale, |c, _| {
                    view.draw_at(c, time, |_, _| {})
                });
                (target.read_rgba(&gpu).unwrap(), canvas.batch_stats())
            };
            let (pixels, stats) = render(&mut ui, false);
            let (expected, _) = render(&mut reference, true);
            assert!(pixels == expected, "frame {ms}");
            if ms == 1100 || ms == 1300 {
                assert_eq!(
                    (stats.draws, stats.reused, stats.uploaded_instances),
                    (1, 64, 0)
                );
                assert_eq!(ui.inspect_at(2., 25.), Some(1));
            }
            if ms == 500 {
                assert_eq!(stats.reused, 0);
            }
        }
    }

    #[test]
    #[ignore = "requires a GPU"]
    fn sparse_color_and_position_updates_touch_only_the_changed_slots() {
        use crate::{shader::Viewport3D, window::Gpu};
        let (gpu, _) = Gpu::new(&wgpu::Instance::default(), None);
        let mut canvas = Canvas::new(&gpu);
        let target = Viewport3D::new(&gpu, &mut canvas, "sparse", [512, 128]).unwrap();
        let xml = format!(
            "<Row><Box class='move'/>{}<Box class='paint'/></Row>",
            "<Box/>".repeat(62)
        );
        let mut ui = Ui::parse(
            &xml,
            "Row{flex-direction:row} Box{width:4px;height:10px;background:red}
            .move{animation:slide 1s linear forwards}
            .paint{animation:tint 1s linear forwards}
            @keyframes slide{from{transform:translateY(0)}to{transform:translateY(20px)}}
            @keyframes tint{from{background:red}to{background:blue}}",
        )
        .unwrap();
        ui.try_layout(256., 64.).unwrap();
        for (ms, bytes, reused) in [
            (0, 64 * 72, 0),
            (500, 72, 62),
            (1000, 72, 62),
            (1100, 0, 64),
        ] {
            canvas.frame(&gpu, target.texture(), 2., |c, _| {
                ui.draw_at(c, Duration::from_millis(ms), |_, _| {})
            });
            assert_eq!(canvas.instance_upload_bytes(), bytes);
            assert_eq!(canvas.batch_stats().reused, reused);
        }
        let pixels = target.read_rgba(&gpu).unwrap();
        let at = |x: usize, y: usize| {
            let i = 4 * (512 * y + x);
            &pixels[i..i + 4]
        };
        assert_eq!(at(4, 50), [255, 0, 0, 255]);
        assert_eq!(at(4, 10), [0, 0, 0, 255]);
        assert_eq!(at(12, 10), [255, 0, 0, 255]);
        assert_eq!(at(508, 10), [0, 0, 255, 255]);
    }
    #[test]
    fn text_updates_keep_unrelated_subtree_matrices() {
        let xml = "<Row><Text id='a'>i</Text><Box id='b'><Box/></Box><Text id='c'>x</Text></Row>";
        let css = "Row{flex-direction:row} Text{width:60px} Box{width:50px}";
        let mut ui = Ui::parse(xml, css).unwrap();
        ui.layout(400., 80.);
        ui.update(0.);
        ui.set_text("a", "hello");
        ui.set_text("c", "abc");
        ui.try_layout(400., 80.).unwrap();
        assert_eq!(ui.scene_stats().transforms, 2);
        let mut moving = Ui::parse(xml, "Row{flex-direction:row} Box{width:50px}").unwrap();
        moving.layout(400., 80.);
        let x = moving.get("b").unwrap().bounds.x;
        moving.set_text("a", "much longer");
        moving.try_layout(400., 80.).unwrap();
        assert!(moving.get("b").unwrap().bounds.x > x);
    }
    #[test]
    fn repeated_text_preserves_retained_geometry() {
        let mut ui = Ui::parse("<Text id='counter'>10</Text>", "").unwrap();
        ui.layout(300., 100.);
        let before = ui.revision;
        assert!(!ui.set_text("missing", "10"));
        assert!(ui.set_text("counter", "10"));
        assert_eq!(ui.revision, before);
        assert_eq!(ui.size, Some((300., 100.)));
        assert!(ui.set_text("counter", "11"));
        assert_ne!(ui.revision, before);
        assert!(ui.size.is_none());
    }
    #[test]
    fn paint_only_hover_skips_subtree_transforms() {
        let mut ui = Ui::parse(
            "<Button id='button'><Box><Box/></Box></Button>",
            "Button{background:red}Button:hover{background:blue}",
        )
        .unwrap();
        ui.layout(100., 50.);
        ui.update(0.);
        let before = ui.elements[0].visual.bg;
        ui.pointer(10., 10., Pointer::Move);
        ui.update(1.);
        assert_ne!(before, ui.elements[0].visual.bg);
        assert_eq!(ui.scene_stats().transforms, 0);
    }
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
    fn drag_stays_captured_and_click_requires_release_inside() {
        let mut ui = Ui::parse(
            "<Box><Slider id='s'/><Button id='b'/></Box>",
            "Slider{height:20px} Button{height:30px}",
        )
        .unwrap();
        ui.layout(100., 100.);
        assert_eq!(
            ui.pointer(50., 10., Pointer::Down),
            Some(Action::Slide("s".into(), 0.5))
        );
        assert_eq!(
            ui.pointer(200., 40., Pointer::Up),
            Some(Action::Slide("s".into(), 1.))
        );
        ui.pointer(10., 35., Pointer::Down);
        assert_eq!(ui.pointer(200., 35., Pointer::Up), None);
        ui.pointer(10., 35., Pointer::Down);
        assert_eq!(
            ui.pointer(10., 35., Pointer::Up),
            Some(Action::Click("b".into()))
        );
    }
    #[test]
    fn transforms_affect_nested_pointer_coordinates_without_reflow() {
        let mut ui=Ui::parse("<Box><Slider id='s'/></Box>",
            "Box{transform:translate(100px,20px)} Slider{height:20px; transform:rotate(90deg) scale(2)}").unwrap();
        ui.layout(100., 100.);
        assert_eq!(ui.elements[1].bounds.x, 0.);
        assert_eq!(ui.pointer(50., 10., Pointer::Down), None);
        let Some(Action::Slide(_, v)) = ui.pointer(150., 73., Pointer::Down) else {
            panic!()
        };
        assert!((v - 0.75).abs() < 0.001);
        let mut hidden = Ui::parse("<Button id='b'/>", "Button{transform:scale(0)}").unwrap();
        hidden.layout(100., 100.);
        hidden.pointer(50., 50., Pointer::Move);
        assert!(!hidden.hovering());
    }
    #[test]
    fn transitions_retarget_from_the_current_frame() {
        let mut ui = Ui::parse(
            "<Button id='b'/>",
            "Button{transition: transform 1s linear, opacity 200ms linear}
             Button:hover{transform:translateY(-10px); opacity:0.4}
             Button:active{transform:scale(0.9)}",
        )
        .unwrap();
        ui.layout(100., 100.);
        ui.update(0.);
        ui.pointer(50., 50., Pointer::Move);
        ui.update(1.);
        ui.update(1.5);
        assert!(ui.animating());
        assert_eq!(ui.elements[0].visual.transform.y, -5.);
        assert_eq!(ui.elements[0].visual.opacity, 0.4);
        ui.cancel();
        ui.update(1.5);
        assert_eq!(ui.elements[0].visual.transform.y, -5.);
        ui.update(2.);
        assert_eq!(ui.elements[0].visual.transform.y, -2.5);
        ui.update(2.5);
        assert!(!ui.animating());
        ui.pointer(50., 50., Pointer::Down);
        ui.update(3.);
        ui.update(4.);
        assert_eq!(ui.elements[0].visual.transform.scale, 0.9);
    }
    #[test]
    fn keyframes_sample_properties_independently_and_hold_the_end() {
        let mut ui = Ui::parse(
            "<Box/>",
            "Box { animation: rise 1s linear forwards; }
            @keyframes rise { from {opacity:0;transform:translateY(40px)}
              50% {opacity:0.8} to {transform:translateY(-10px);opacity:0.9} }",
        )
        .unwrap();
        ui.update(0.5);
        let v = ui.elements[0].visual;
        assert_eq!(v.opacity, 0.8);
        assert_eq!(v.transform.y, 15.);
        assert!(ui.animating());
        ui.update(1.);
        assert_eq!(ui.elements[0].visual.opacity, 0.9);
        assert!(!ui.animating());
        ui.restart_animations();
        ui.update(41.);
        assert_eq!(ui.elements[0].visual.opacity, 0.);
        assert!(ui.animating());
    }
    #[test]
    fn keyframe_iteration_and_validation() {
        let frames = "@keyframes pulse { 0%,100% { opacity: 0; } 25% {opacity:1} }";
        let mut ui = Ui::parse(
            "<Box/>",
            &format!("{frames} Box{{animation:pulse 500ms linear 2 alternate}}"),
        )
        .unwrap();
        ui.update(0.875);
        assert_eq!(ui.elements[0].visual.opacity, 1.);
        ui.update(1.);
        assert_eq!(ui.elements[0].visual.opacity, 1.);
        assert!(!ui.animating());
        let mut ui = Ui::parse(
            "<Box/>",
            &format!("{frames} Box{{animation:pulse 1s linear infinite}}"),
        )
        .unwrap();
        ui.update(501.125);
        assert_eq!(ui.elements[0].visual.opacity, 0.5);
        assert!(ui.animating());
        for css in [
            "Box{animation:nope 1s}",
            "@keyframes bad{101%{opacity:1}}",
            "@keyframes bad{0%{height:1px}}",
            "Box{transition:opacity -1s}",
            "Box{transform:translateY(1invalid)}",
        ] {
            assert!(Ui::parse("<Box/>", css).is_err(), "{css}");
        }
    }
    #[test]
    fn milliseconds_end_on_the_requested_frame() {
        let mut ui=Ui::parse("<Box/>","Box {animation: fade 200ms linear 3} @keyframes fade { from {opacity:0} to {opacity:0.5} }").unwrap();
        ui.update(0.2);
        assert_eq!(ui.elements[0].visual.opacity, 0.);
        ui.update(0.6);
        assert!(!ui.animating());
        assert_eq!(ui.elements[0].visual.opacity, 1.);
    }
    #[test]
    fn cascade_variables_math_and_structural_selectors() {
        let mut ui = Ui::parse(
            "<Box><Text/><Text id='second' class='card' role='note'/></Box>",
            "
        :root { --base: 5px; font-size: 20px; color: hsl(120 100% 50%); }
        #second { width: 10px; }
        Box > Text.card[role='note']:nth-child(2) { width: calc(2em + var(--base) * 2) !important; }
        .other,Text + Text { height: clamp(5px, var(--missing, 1rem), 50px); }
        ",
        )
        .unwrap();
        ui.layout(300., 200.);
        let el = &ui.elements[2];
        assert_eq!((el.bounds.w, el.bounds.h), (50., 20.));
        assert_eq!(el.style.color, Color::rgb(0, 255, 0));
        for c in [
            "oklch(70% 0.18 280)",
            "rgba(255, 0, 0, 0.4)",
            "hsla(25, 50%, 50%, 0.5)",
            "#fda",
        ] {
            assert!(crate::style::color(c).is_ok(), "{c}");
        }
        assert!(Ui::parse("<Box/>", "Box{--a:var(--b);--b:var(--a);width:var(--a)}").is_err());
    }
    #[test]
    fn responsive_style_and_text_measurement() {
        let mut ui = Ui::parse(
            "<Box><Text id='a'>Hello World</Text></Box>",
            "
        Box {padding:10px} Text {font-size: 16px; line-height: 20px; width:50vw}
        @media (max-width:400px) { Text {width:100px} }
        @container (max-width:200px){ Text {width:52px} }
        @media (prefers-color-scheme: light) {Text {color: black}}",
        )
        .unwrap();
        ui.layout(500., 180.);
        assert_eq!(ui.elements[1].bounds.w, 250.);
        ui.layout(340., 180.);
        assert_eq!(ui.elements[1].bounds.w, 100.);
        ui.set_dark(false);
        ui.layout(220., 180.);
        assert_eq!(ui.elements[1].bounds.w, 52.);
        assert!(ui.elements[1].bounds.h >= 40.);
        assert_eq!(ui.elements[1].style.color, Color::black());
        ui.pointer(10., 15., Pointer::Down);
        ui.pointer(160., 55., Pointer::Up);
        assert_eq!(ui.selected_text(), Some("Hello World"));
    }
    #[test]
    fn scroll_hit_testing_clipping_sticky_and_timeline() {
        let mut ui = Ui::parse(
            "<Box><Box id='port'><Text id='top'/><Button id='a'/><Button id='b'/></Box></Box>",
            "
        #port {height:100px; overflow:auto}
        #top {height:20px; position:sticky; top:0;z-index:1}
        Button {height:90px}
        #b {animation:fade 1s linear forwards; animation-timeline:scroll()}
        @keyframes fade{from{opacity:0}to{opacity:1}}",
        )
        .unwrap();
        ui.layout(300., 300.);
        assert_eq!(ui.inspect_at(30., 135.), Some(0));
        assert!(ui.scroll(25., 75., 0., 50.));
        ui.update(2.);
        assert_eq!(ui.inspect_at(25., 10.), Some(2));
        assert_eq!(ui.inspect_at(25., 70.), Some(4));
        assert_eq!(ui.elements[4].visual.opacity, 0.5);
        ui.pointer(25., 70., Pointer::Down);
        assert_eq!(
            ui.pointer(25., 70., Pointer::Up),
            Some(Action::Click("b".into()))
        );
    }
    #[test]
    fn scrolling_snaps_over_time() {
        let mut ui=Ui::parse("<View><Box/><Box/><Box/></View>","View{overflow:auto;scroll-behavior:smooth;scroll-snap-type:y mandatory}Box{height:100px;scroll-snap-align:start}").unwrap();
        ui.layout(200., 100.);
        assert!(ui.scroll(20., 20., 0., 5.));
        ui.update(0.);
        ui.update(0.11);
        assert!((0.0..100.0).contains(&ui.elements[0].scroll.1));
        ui.update(0.25);
        assert_eq!(ui.elements[0].scroll.1, 100.);
        assert!(!ui.animating());
    }
    #[test]
    fn reject_invalid_documents() {
        assert!(Ui::parse("<Box>", "").is_err());
        assert!(Ui::parse("<Box/>", "Box { backgrond: #123456; }").is_err());
        assert!(Ui::parse("<Box id='a'><Text id='a'/></Box>", "").is_err());
    }
}

impl crate::reactive::TextTarget for Ui {
    fn has_target(&self, id: &str) -> bool {
        self.get(id).is_some()
    }
    fn write_text(&mut self, id: &str, value: &str) {
        self.set_text(id, value);
    }
}

#[cfg(test)]
mod bindings {
    use crate::reactive::inbox;
    use std::{cell::RefCell, rc::Rc};
    #[test]
    fn async_inbox_and_text_binding() {
        let view = Rc::new(RefCell::new(
            crate::ui::Ui::parse("<Text id='value'/>", "").unwrap(),
        ));
        let (tx, inbox) = inbox(0);
        let sub = inbox.value.bind_text(&view, "value").unwrap();
        std::thread::spawn(move || {
            tx.send(4).unwrap();
            tx.send(9).unwrap();
        })
        .join()
        .unwrap();
        assert!(inbox.drain());
        assert_eq!(view.borrow().elements()[0].text, "9");
        drop(sub);
        inbox.value.set(14);
        assert_eq!(view.borrow().elements()[0].text, "9");
    }
}
