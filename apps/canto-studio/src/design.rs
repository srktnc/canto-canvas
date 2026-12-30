//! Document operations in artboard coordinates, independent of DPI and view zoom.
use super::*;
use std::collections::BTreeSet;

#[derive(Clone)]
pub struct Checkpoint {
    project: Project,
    primary: usize,
    selected: BTreeSet<usize>,
    time: u16,
}

#[derive(Clone, Copy, Debug)]
pub enum Arrange {
    Left,
    CenterX,
    Right,
    Top,
    CenterY,
    Bottom,
    Row,
    Column,
}

impl Studio {
    pub fn select(&mut self, index: usize) {
        self.selection.clear();
        self.selection.insert(index);
        self.make_primary(index);
    }
    pub fn make_primary(&mut self, index: usize) {
        self.selected = index;
        self.binding_editor();
        self.stop = 0;
        self.node = 0;
        if let Some(id) = self.selected_group()
            && let Some(stack) = self.project.stacks.get(&id)
        {
            self.gap = stack.gap as f32;
        }
        self.editor = Editor::new(
            self.project.layers[index]
                .text
                .as_deref()
                .unwrap_or_default(),
            false,
        );
    }
    pub fn toggle(&mut self, index: usize) {
        if self.selection.contains(&index) {
            if self.selection.len() > 1 {
                self.selection.remove(&index);
                if self.selected == index {
                    self.make_primary(*self.selection.last().unwrap());
                }
            }
        } else {
            self.selection.insert(index);
            self.make_primary(index)
        }
    }
    fn snapshot(&self) -> Checkpoint {
        Checkpoint {
            project: self.project.clone(),
            selected: self.selection.clone(),
            primary: self.selected,
            time: self.time,
        }
    }
    pub fn checkpoint(&mut self) {
        if self.undo.len() == 64 {
            self.undo.remove(0);
        }
        self.undo.push(self.snapshot());
        self.redo.clear();
    }
    pub fn restore(&mut self, undo: bool) {
        let saved = if undo {
            self.undo.pop()
        } else {
            self.redo.pop()
        };
        if let Some(saved) = saved {
            let current = self.snapshot();
            if undo {
                self.redo.push(current)
            } else {
                self.undo.push(current)
            }
            self.drag = None;
            self.playing = None;
            self.time = saved.time;
            self.project = saved.project;
            self.board_index = self.board_index.min(self.project.boards.len() - 1);
            self.selection = saved.selected;
            self.make_primary(saved.primary);
            self.scroll = self.scroll.min(self.project.layers.len().saturating_sub(1));
            self.rebuild();
        }
    }

    pub fn duplicate(&mut self) {
        self.copy_selection(false)
    }
    pub fn unlink(&mut self) {
        if self
            .selection
            .iter()
            .any(|&i| self.project.layers[i].link.is_some())
        {
            self.checkpoint();
            for &i in &self.selection {
                self.project.layers[i].link = None;
            }
            self.rebuild();
            self.message = "Detached appearance".into();
        }
    }
    pub fn sync_links(&mut self) {
        let mut seen = BTreeSet::new();
        for i in std::iter::once(self.selected).chain(self.selection.iter().copied()) {
            let Some(link) = self.project.layers[i].link else {
                continue;
            };
            if !seen.insert(link) {
                continue;
            }
            let source = self.project.layers[i].clone();
            for target in &mut self.project.layers {
                if target.link == Some(link) {
                    target.copy_appearance(&source)
                }
            }
        }
    }
    pub fn copy_selection(&mut self, linked: bool) {
        if self.project.layers.len() + self.selection.len() > 128 {
            self.message = "128 layer limit".into();
            return;
        }
        self.checkpoint();
        let start = self.project.layers.len();
        let mut primary = start;
        let mut remap = std::collections::BTreeMap::new();
        let mut next_id = self.project.free_group();
        let existing: BTreeSet<_> = self
            .project
            .layers
            .iter()
            .flat_map(|l| l.groups.iter().copied())
            .collect();
        for &index in &self.selection {
            if index == self.selected {
                primary = self.project.layers.len()
            }
            let mut next = self.project.layers[index].clone();
            if linked {
                if next.link.is_none() {
                    let id = (1..)
                        .find(|&n| !self.project.layers.iter().any(|l| l.link == Some(n)))
                        .unwrap();
                    self.project.layers[index].link = Some(id);
                    next.link = Some(id);
                }
                next.name.push_str(" linked");
            } else {
                next.link = None;
                next.name.push_str(" copy");
            }
            next.id = None;
            next.translate(12., 12.);
            next.groups
                .retain(|&id| self.members(id).is_subset(&self.selection));
            for id in &mut next.groups {
                *id = *remap.entry(*id).or_insert_with(|| {
                    while existing.contains(&next_id) {
                        next_id += 1;
                    }
                    let fresh = next_id;
                    next_id += 1;
                    if let Some(stack) = self.project.stacks.get(id).copied() {
                        self.project.stacks.insert(fresh, stack);
                    }
                    fresh
                });
            }
            self.project.layers.push(next);
        }
        self.selection = (start..self.project.layers.len()).collect();
        self.make_primary(primary);
        self.scroll = 0;
        self.rebuild()
    }
    pub fn remove_selection(&mut self) {
        if self.selection.len() == self.project.layers.len() {
            self.message = "Keep at least one layer in the document".into();
            return;
        }
        self.checkpoint();
        let lowest = *self.selection.first().unwrap();
        for &i in self.selection.iter().rev() {
            self.project.layers.remove(i);
        }
        self.project
            .stacks
            .retain(|id, _| self.project.layers.iter().any(|l| l.groups.contains(id)));
        let last = self.project.layers.len() - 1;
        self.select(lowest.min(last));
        self.scroll = self.scroll.min(last);
        self.rebuild();
    }
    pub fn reorder(&mut self, forward: bool) {
        let mut ids = self.selection.iter().copied().collect::<Vec<_>>();
        if forward {
            ids.reverse()
        }
        self.checkpoint();
        for i in ids {
            let next = if forward {
                (i + 1).min(self.project.layers.len() - 1)
            } else {
                i.saturating_sub(1)
            };
            if self.selection.contains(&next) {
                continue;
            }
            self.project.layers.swap(i, next);
            self.selection.remove(&i);
            self.selection.insert(next);
            if i == self.selected {
                self.selected = next
            }
        }
        self.rebuild();
    }
    pub fn group_bounds(&self) -> Rect {
        self.selection
            .iter()
            .map(|&i| self.project.layers[i].bounds(self.time))
            .reduce(layout::union)
            .unwrap()
    }
    pub fn arrange(&mut self, mode: Arrange) {
        self.checkpoint();
        let group = self.group_bounds();
        let canvas = if self.selection.len() == 1 {
            Rect::new(
                0.,
                0.,
                self.project.boards[0][0].into(),
                self.project.boards[0][1].into(),
            )
        } else {
            group
        };
        let mut entries = self
            .selection
            .iter()
            .map(|&i| (i, self.project.layers[i].bounds(self.time)))
            .collect::<Vec<_>>();
        match mode {
            Arrange::Row => entries.sort_by(|a, b| a.1.x.total_cmp(&b.1.x)),
            Arrange::Column => entries.sort_by(|a, b| a.1.y.total_cmp(&b.1.y)),
            _ => (),
        }
        let (mut x, mut y) = (group.x, group.y);
        for (id, r) in entries {
            let (left, top) = match mode {
                Arrange::Left => (canvas.x, r.y),
                Arrange::CenterX => (canvas.center().0 - r.w / 2., r.y),
                Arrange::Right => (canvas.x + canvas.w - r.w, r.y),
                Arrange::Top => (r.x, canvas.y),
                Arrange::CenterY => (r.x, canvas.center().1 - r.h / 2.),
                Arrange::Bottom => (r.x, canvas.y + canvas.h - r.h),
                Arrange::Row | Arrange::Column => (x, y),
            };
            self.project.layers[id].position(self.time, left, top);
            if matches!(mode, Arrange::Row) {
                x += r.w + self.gap
            } else {
                y += r.h + self.gap
            }
        }
        self.rebuild()
    }
    pub fn nudge(&mut self, x: f32, y: f32) {
        self.playing = None;
        self.checkpoint();
        for &i in &self.selection {
            let layer = &mut self.project.layers[i];
            let r = layer.bounds(self.time);
            layer.position(self.time, r.x + x, r.y + y);
        }
        self.rebuild()
    }

    pub fn step_key(&mut self, forward: bool) {
        self.playing = None;
        let keys = &self.project.layers[self.selected].keys;
        self.time = if forward {
            keys.range(self.time + 1..).next().map_or(END, |(&t, _)| t)
        } else {
            keys.range(..self.time).next_back().map_or(0, |(&t, _)| t)
        };
    }
    pub fn begin_key(&mut self, t: u16) {
        self.time = t;
        self.playing = None;
        self.dragged = false;
        self.drag = Some(Drag {
            tool: Tool::KeyAt(t),
            origin: self.pointer,
            initial: Rect::default(),
            value: 0.,
        });
    }
    pub fn retime(&mut self, t: u16) {
        if t == self.time {
            return;
        }
        if self.project.layers[self.selected].keys.contains_key(&t) {
            self.message = "That time already has a keyframe".into();
            return;
        }
        if !self.dragged {
            self.checkpoint();
            self.dragged = true;
        }
        let keys = &mut self.project.layers[self.selected].keys;
        if let Some(value) = keys.remove(&self.time) {
            keys.insert(t, value);
            let segments = &mut self.project.layers[self.selected].segments;
            if let Some(curve) = segments.remove(&self.time) {
                segments.insert(t, curve);
            }
            self.time = t;
            self.message = format!("Position key moved to {:.2} s", t as f32 / 100.);
            self.rebuild()
        }
    }
    pub fn fit(&mut self) {
        self.pan = (0., 0.);
        self.magnification = 1.;
    }
    pub fn zoom_at(&mut self, anchor: (f32, f32), factor: f32) {
        let new = (self.magnification * factor).clamp(0.25, 5.);
        let ratio = new / self.magnification;
        let (x, y) = self.viewport.center();
        self.pan = (
            anchor.0 - x - (anchor.0 - x - self.pan.0) * ratio,
            anchor.1 - y - (anchor.1 - y - self.pan.1) * ratio,
        );
        self.magnification = new;
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn linked_styles_round_trip_and_detach_without_moving_instances() {
        let mut s = Studio::new();
        s.select(0);
        s.toggle(1);
        s.copy_selection(true);
        let first = *s.selection.first().unwrap();
        assert_ne!(s.project.layers[0].link, s.project.layers[1].link);
        s.select(0);
        s.toggle(first);
        s.project.layers[first].opacity = 0.43;
        s.rebuild();
        assert_eq!(s.project.layers[0].opacity, 0.43);
        assert_eq!(s.project.layers[0].x + 12., s.project.layers[first].x);
        let (xml, css) = s.project.source();
        let round = Project::from_sources(&xml, &css).unwrap();
        assert_eq!(round.layers[first].link, Some(1));
        assert!(
            Project::from_sources(&xml, &css.replacen("opacity: 0.43", "opacity: 0.1", 1)).is_err()
        );
        let json = serde_json::to_string(&s.project).unwrap();
        let restored: Project = serde_json::from_str(&json).unwrap();
        restored.validate_structure().unwrap();
        assert_eq!(restored.layers[first].link, Some(1));
        s.select(first);
        s.unlink();
        s.project.layers[first].opacity = 1.;
        s.rebuild();
        assert_eq!(s.project.layers[0].opacity, 0.43);
        s.restore(true);
        assert_eq!(s.project.layers[first].link, Some(1));
        s.duplicate();
        assert!(s.project.layers[s.selected].link.is_none());
    }

    #[test]
    fn group_edits_restore_indices_and_stacking_order() {
        let mut s = Studio::new();
        s.select(4);
        s.toggle(5);
        s.toggle(6);
        let before = s.group_bounds();
        s.nudge(12., -10.);
        assert_eq!(s.group_bounds().x, before.x + 12.);
        s.arrange(Arrange::Column);
        assert_eq!(
            s.project.layers[5].y,
            s.project.layers[4].y + s.project.layers[4].h + s.gap
        );
        s.duplicate();
        assert_eq!(s.selection.len(), 3);
        assert_eq!(s.project.layers.len(), 10);
        s.reorder(false);
        assert_eq!(s.selected, 8);
        s.remove_selection();
        assert_eq!(s.project.layers.len(), 7);
        s.restore(true);
        assert_eq!(s.project.layers.len(), 10);
        assert_eq!(s.selection.len(), 3);
        s.restore(false);
        assert_eq!(s.project.layers.len(), 7);
    }
    #[test]
    fn retiming_preserves_keys_and_records_one_undo() {
        let mut s = Studio::new();
        s.step_key(true);
        assert_eq!(s.time, 150);
        s.begin_key(150);
        s.retime(160);
        s.retime(175);
        s.retime(300);
        assert_eq!(s.time, 175);
        assert_eq!(s.undo.len(), 1);
        assert_eq!(s.project.layers[0].keys[&175], (376., 25.));
        assert_eq!(s.project.layers[0].keys[&300], (376., 67.));
        s.restore(true);
        assert_eq!(s.time, 150);
        assert!(s.project.layers[0].keys.contains_key(&150));
        s.step_key(false);
        assert_eq!(s.time, 0);
    }
    #[test]
    fn zoom_keeps_pointer_anchor() {
        let mut s = Studio::new();
        s.viewport = Rect::new(20., 30., 800., 640.);
        let anchor = (360., 130.);
        let center = s.viewport.center();
        s.pan = (24., -15.);
        let point = (anchor.0 - center.0 - s.pan.0, anchor.1 - center.1 - s.pan.1);
        s.zoom_at(anchor, 2.);
        assert_eq!(anchor.0, center.0 + s.pan.0 + point.0 * 2.);
        assert_eq!(anchor.1, center.1 + s.pan.1 + point.1 * 2.);
        s.fit();
        assert_eq!(s.pan, (0., 0.));
    }
}

impl Studio {
    pub fn marquee(&self) -> Option<Rect> {
        let drag = self.drag?;
        if !matches!(drag.tool, Tool::Marquee) {
            return None;
        }
        let (a, b) = drag.origin;
        let (x, y) = self.pointer;
        Some(Rect::new(a.min(x), b.min(y), (x - a).abs(), (y - b).abs()))
    }
    /// Use containment so a small marquee never selects a background.
    pub fn select_rect(&mut self, r: Rect, extend: bool) {
        if self.zoom <= 0. || r.w < 3. || r.h < 3. {
            return;
        }
        let x = (r.x - self.board.x) / self.zoom;
        let y = (r.y - self.board.y) / self.zoom;
        let mut found = BTreeSet::new();
        for (i, layer) in self.project.layers.iter().enumerate() {
            let b = layer.bounds(self.time);
            if !layer.hidden
                && b.x >= x
                && b.y >= y
                && b.x + b.w <= x + r.w / self.zoom
                && b.y + b.h <= y + r.h / self.zoom
            {
                found.insert(i);
            }
        }
        if let Some(&primary) = found.last() {
            if !extend {
                self.selection.clear()
            }
            self.selection.extend(found);
            self.make_primary(primary);
        }
    }
}
#[test]
fn marquee_uses_board_scale_and_ignores_hidden_layers() {
    let mut s = Studio::new();
    s.project.layers = vec![
        Layer::new("Base", [0., 0., 200., 200.], COLORS[0]),
        Layer::new("Dot", [10., 10., 20., 20.], COLORS[1]),
        Layer::new("Hidden", [10., 10., 20., 20.], COLORS[2]),
    ];
    s.project.layers[2].hidden = true;
    s.board = Rect::new(100., 80., 400., 400.);
    s.zoom = 2.;
    s.drag = Some(Drag {
        tool: Tool::Marquee,
        origin: (165., 145.),
        initial: Rect::default(),
        value: 0.,
    });
    s.pointer = (115., 95.);
    s.drag_to();
    s.select_rect(s.marquee().unwrap(), false);
    assert_eq!(s.selection, BTreeSet::from([1]));
    assert!(s.undo.is_empty());
}

impl Studio {
    pub fn drop_preview(&self) -> Option<(Rect, (f32, f32))> {
        let d = self.drag?;
        if !d.tool.inserts()
            || self.preview
            || self.board_index != 0
            || self.zoom <= 0.
            || !inside(self.viewport, self.pointer)
            || !inside(self.board, self.pointer)
        {
            return None;
        }
        let (w, h) = match d.tool {
            Tool::Add(true) => (300., 62.),
            Tool::Add(false) => (128., 100.),
            Tool::InsertAsset(_) => (256., 180.),
            Tool::InsertGroup(id) => {
                let b = self
                    .members(id)
                    .into_iter()
                    .map(|i| self.project.layers[i].bounds(self.time))
                    .reduce(layout::union)?;
                (b.w, b.h)
            }
            _ => return None,
        };
        let (width, height) = self.board_size();
        let x = ((self.pointer.0 - self.board.x) / self.zoom - w / 2.)
            .round()
            .clamp(0., (width - w).max(0.));
        let y = ((self.pointer.1 - self.board.y) / self.zoom - h / 2.)
            .round()
            .clamp(0., (height - h).max(0.));
        Some((
            Rect::new(
                self.board.x + x * self.zoom,
                self.board.y + y * self.zoom,
                w * self.zoom,
                h * self.zoom,
            ),
            (x, y),
        ))
    }
    pub fn release(&mut self, c: &mut Canvas) {
        if let Some(Drag {
            tool: Tool::Select(from),
            origin,
            ..
        }) = self.drag
        {
            self.drag = None;
            if (self.pointer.1 - origin.1).abs() > 4. {
                self.drop_layer(from);
            }
            return;
        }
        if let Some(rect) = self.marquee() {
            self.select_rect(rect, self.mods.shift_key())
        }
        let drop = self.drop_preview();
        let Some(d) = self.drag.take().filter(|d| d.tool.inserts()) else {
            return;
        };
        let moved = (self.pointer.0 - d.origin.0).hypot(self.pointer.1 - d.origin.1) > 4.;
        if moved && drop.is_none() {
            return;
        }
        let count = self.project.layers.len();
        let needed = if let Tool::InsertGroup(id) = d.tool {
            self.members(id).len()
        } else {
            1
        };
        if needed == 0 || count + needed > 128 {
            self.message = "Cannot insert selection".into();
            return;
        }
        let before = self.snapshot();
        self.click(c, d.tool);
        if self.project.layers.len() == count {
            return;
        }
        if let Some(saved) = self.undo.last_mut() {
            *saved = before
        }
        if let Some((_, (x, y))) = drop {
            let b = self.group_bounds();
            for layer in &mut self.project.layers[count..] {
                layer.translate(x - b.x, y - b.y)
            }
            self.rebuild();
        }
    }
}
#[test]
#[ignore = "requires GPU"]
fn dropping_a_shape_commits_once_and_outside_drop_cancels() {
    let (g, _) = Gpu::new(&wgpu::Instance::default(), None);
    let mut c = Canvas::new(&g);
    let mut s = Studio::new();
    let n = s.project.layers.len();
    s.zoom = 0.5;
    s.board = Rect::new(230., 140., 320., 210.);
    s.viewport = s.board;
    let drag = Drag {
        tool: Tool::Add(false),
        origin: (150., 110.),
        initial: Rect::default(),
        value: 0.,
    };
    s.drag = Some(drag);
    s.pointer = (210., 100.);
    s.drag_to();
    s.release(&mut c);
    assert!(s.undo.is_empty());
    s.drag = Some(drag);
    s.pointer = (390., 245.);
    s.drag_to();
    s.release(&mut c);
    assert_eq!(s.project.layers[n].bounds(0).center(), (320., 210.));
    assert_eq!(s.undo.len(), 1);
    s.restore(true);
    assert_eq!(s.project.layers.len(), n);
}

#[test]
fn per_key_easing_round_trips_and_follows_retiming() {
    let mut s = Studio::new();
    let sun = &mut s.project.layers[0];
    let before = sun.bounds(75).y;
    let after = sun.bounds(225).y;
    sun.segments.insert(0, [0.42, 0., 1., 1.]);
    assert!(sun.bounds(75).y > before + 1.);
    assert_eq!(sun.bounds(225).y, after);
    let (xml, css) = s.project.source();
    let restored = Project::from_sources(&xml, &css).unwrap();
    assert_eq!(restored.layers[0].segments, s.project.layers[0].segments);
    assert_eq!(restored.source(), (xml.clone(), css.clone()));
    canto_canvas::compiler::compile(&xml, &css).unwrap();
    s.begin_key(0);
    s.retime(35);
    assert!(s.project.layers[0].segments.contains_key(&35));
    s.restore(true);
    assert!(s.project.layers[0].segments.contains_key(&0));
}
