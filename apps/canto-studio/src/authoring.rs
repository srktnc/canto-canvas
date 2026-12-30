//! Interactive authoring operations independent of the native event loop.
use super::*;

#[cfg(test)]
pub(super) fn measure<T>(phase: u16, label: &str, mut operation: impl FnMut() -> T) {
    let mut samples = Vec::with_capacity(31);
    for i in 0..35 {
        let start = Instant::now();
        let result = std::hint::black_box(operation());
        let elapsed = start.elapsed().as_nanos();
        drop(result);
        if i >= 4 {
            samples.push(elapsed);
        }
    }
    samples.sort_unstable();
    println!("SAMPLE {phase},{label},{},{}", samples[15], samples[29]);
}

/// Constrain the corner handle to the starting aspect ratio on Shift.
pub fn resize(r: Rect, dx: f32, dy: f32, proportional: bool) -> (f32, f32) {
    if !proportional {
        return ((r.w + dx).round().max(8.), (r.h + dy).round().max(8.));
    }
    let scale = 1. + (dx * r.w + dy * r.h) / (r.w * r.w + r.h * r.h);
    let scale = scale.max(8. / r.w.min(r.h));
    (r.w * scale, r.h * scale)
}

#[test]
fn probe_287_resize() {
    let r = Rect::new(0., 0., 100., 50.);
    assert_eq!(resize(r, 100., 50., true), (200., 100.));
    assert_eq!(resize(r, -100., -100., true), (16., 8.));
    assert_eq!(resize(r, 20., 10., false), (120., 60.));
    measure(287, "resize_128", || {
        (0..128)
            .map(|x| resize(std::hint::black_box(r), x as f32, 10., true).0)
            .sum::<f32>()
    });
}

impl Studio {
    /// A drop takes the destination layer's stack index, not its group.
    pub fn drop_layer(&mut self, from: usize) {
        let Some(to) = self
            .targets
            .iter()
            .rev()
            .find_map(|(bounds, tool)| match tool {
                Tool::Select(to) if inside(*bounds, self.pointer) => Some(*to),
                _ => None,
            })
        else {
            return;
        };
        if from == to || from >= self.project.layers.len() || to >= self.project.layers.len() {
            return;
        }
        self.checkpoint();
        let layer = self.project.layers.remove(from);
        self.project.layers.insert(to, layer);
        self.select(to);
        self.rebuild();
    }
}

#[test]
fn probe_288_stack_drop() {
    let mut s = Studio::new();
    let original = s.project.source();
    s.targets
        .push((Rect::new(0., 0., 80., 30.), Tool::Select(2)));
    s.pointer = (10., 10.);
    s.drop_layer(0);
    assert_eq!(s.selected, 2);
    s.restore(true);
    assert_eq!(s.project.source(), original);
    s.pointer = (100., 10.);
    s.drop_layer(0);
    assert!(s.undo.is_empty());
    s.pointer = (10., 10.);
    measure(288, "drop_and_undo", || {
        s.drop_layer(0);
        s.restore(true);
    });
}

impl Studio {
    /// Walk only ancestors of the primary layer, retaining that layer as anchor.
    pub fn hierarchy_step(&mut self, parent: bool) {
        let primary = self.selected;
        let chain = &self.project.layers[primary].groups;
        let mut options: Vec<_> = chain.iter().map(|&id| self.members(id)).collect();
        options.push([primary].into());
        let next = if parent {
            options
                .into_iter()
                .rev()
                .find(|set| set.len() > self.selection.len() && set.is_superset(&self.selection))
        } else {
            options
                .into_iter()
                .find(|set| set.len() < self.selection.len() && set.is_subset(&self.selection))
        };
        if let Some(next) = next {
            self.selection = next;
            self.make_primary(primary);
            for id in &self.project.layers[primary].groups {
                self.collapsed.remove(id);
            }
            self.message = format!(
                "{} selected · {}",
                self.selection.len(),
                self.project.layers[primary].name
            );
        }
    }
}

#[test]
fn probe_289_hierarchy() {
    let mut s = Studio::new();
    for (i, layer) in s.project.layers.iter_mut().take(3).enumerate() {
        layer.groups = if i < 2 { vec![1, 2] } else { vec![1] };
    }
    s.select(1);
    s.hierarchy_step(true);
    assert_eq!(s.selection, s.members(2));
    s.hierarchy_step(true);
    assert_eq!(s.selection, s.members(1));
    s.hierarchy_step(false);
    s.hierarchy_step(false);
    assert_eq!(s.selection, [1].into());
    assert!(s.undo.is_empty());
    measure(289, "hierarchy_up_down", || {
        s.hierarchy_step(true);
        s.hierarchy_step(false);
    });
}

impl Studio {
    pub fn copy_style(&mut self) {
        self.copied_style = Some(self.project.layers[self.selected].clone());
        self.message = "Copied appearance · F5 to apply".into();
    }
    pub fn paste_style(&mut self) {
        let Some(style) = &self.copied_style else {
            self.message = "F4 copies a layer's appearance".into();
            return;
        };
        let compatible = |l: &Layer| {
            l.asset.is_some() == style.asset.is_some() && l.text.is_some() == style.text.is_some()
        };
        if self
            .selection
            .iter()
            .any(|&i| !compatible(&self.project.layers[i]))
        {
            self.message = "Select layers of the same kind as the source".into();
            return;
        }
        if self
            .selection
            .iter()
            .all(|&i| self.project.layers[i].matches_appearance(style))
        {
            return;
        }
        self.checkpoint();
        for &i in &self.selection {
            self.project.layers[i].copy_appearance(self.copied_style.as_ref().unwrap());
        }
        self.rebuild();
        self.message = "Applied appearance".into();
    }
}

#[test]
fn probe_290_style() {
    let mut s = Studio::new();
    s.copy_style();
    s.select(5);
    s.paste_style();
    assert!(s.undo.is_empty());
    s.select(1);
    s.toggle(2);
    let old = s.project.source();
    s.paste_style();
    for i in [1, 2] {
        assert!(s.project.layers[i].matches_appearance(&s.project.layers[0]));
    }
    s.restore(true);
    assert_eq!(old, s.project.source());
    let mut target = s.project.layers[1].clone();
    measure(290, "apply_appearance_128", || {
        for _ in 0..128 {
            target.copy_appearance(std::hint::black_box(&s.project.layers[0]))
        }
    });
}

impl Project {
    /// Count visible, partially or fully out-of-bounds layers in the base layout.
    fn overflow(&self, ui: &mut Ui) -> Result<Vec<usize>, String> {
        self.boards
            .iter()
            .map(|&[w, h]| {
                let (w, h) = (f32::from(w), f32::from(h));
                ui.try_layout(w, h)?;
                Ok(self
                    .layers
                    .iter()
                    .zip(ui.elements().iter().skip(1))
                    .filter(|(layer, el)| {
                        let b = el.bounds;
                        !layer.hidden
                            && (b.x < -0.5
                                || b.y < -0.5
                                || b.x + b.w > w + 0.5
                                || b.y + b.h > h + 0.5)
                    })
                    .count())
            })
            .collect()
    }
}
impl Studio {
    pub fn review_boards(&mut self) {
        let result = self
            .project
            .view()
            .and_then(|mut view| self.project.overflow(&mut view));
        match result {
            Ok(counts) => {
                let n = counts.len();
                let next = (1..=n)
                    .map(|i| (self.board_index + i) % n)
                    .find(|&i| counts[i] > 0);
                if let Some(index) = next {
                    self.board_index = index;
                    self.fit();
                    self.message = format!(
                        "Board {} of {n} · {} layer(s) outside layout bounds · F8 next",
                        index + 1,
                        counts[index]
                    );
                } else {
                    self.message = format!("All {n} boards fit at layout time");
                }
            }
            Err(e) => self.message = e,
        }
    }
}

#[test]
fn probe_294_boards() {
    let mut studio = Studio::new();
    studio.project.layers = vec![Layer::new("fixed", [420., 40., 200., 80.], COLORS[0])];
    studio.project.layers[0].pixels = [true; 4];
    let mut ui = studio.project.view().unwrap();
    assert_eq!(studio.project.overflow(&mut ui).unwrap(), [0, 1]);
    studio.review_boards();
    assert_eq!(studio.board_index, 1);
    assert!(studio.undo.is_empty());
    measure(294, "check_two_boards", || {
        studio.project.overflow(&mut ui).unwrap()
    });
}

impl Studio {
    /// Apply one semantic role to the selection and any linked instances.
    pub fn theme_selection(&mut self) {
        let t = canto_canvas::shadcn::DARK;
        let roles = [
            t.primary,
            t.secondary,
            t.success,
            t.danger,
            t.background,
            t.card,
        ];
        let color = &self.project.layers[self.selected].color;
        let index = roles
            .iter()
            .position(|role| color.trim_start_matches('#') == *role)
            .map_or(0, |i| (i + 1) % roles.len());
        let links: Vec<_> = self
            .selection
            .iter()
            .filter_map(|i| self.project.layers[*i].link)
            .collect();
        self.checkpoint();
        for (i, layer) in self.project.layers.iter_mut().enumerate() {
            if self.selection.contains(&i) || layer.link.is_some_and(|id| links.contains(&id)) {
                layer.color = format!("#{}", roles[index]);
            }
        }
        self.rebuild();
        self.message = format!(
            "shadcn · {}  /  T next role",
            [
                "Primary",
                "Secondary",
                "Success",
                "Danger",
                "Background",
                "Card"
            ][index]
        );
    }
}
#[test]
fn probe_367_theme() {
    let mut s = Studio::new();
    let before = s.project.source();
    s.theme_selection();
    assert_ne!(s.project.source(), before);
    s.restore(true);
    assert_eq!(s.project.source(), before);
    measure(367, "apply_theme_selection", || s.theme_selection());
}

impl Studio {
    pub fn distribute(&mut self, vertical: bool) {
        if self.selection.len() < 3
            || self.selection.iter().any(|&i| {
                self.project.layers[i]
                    .groups
                    .iter()
                    .any(|id| self.project.stacks.contains_key(id))
            })
        {
            self.message = "Select three or more free layers".into();
            return;
        }
        let mut rows: Vec<_> = self
            .selection
            .iter()
            .map(|&i| {
                let r = self.project.layers[i].bounds(self.time);
                if vertical {
                    (i, r.y, r.h)
                } else {
                    (i, r.x, r.w)
                }
            })
            .collect();
        rows.sort_by(|a, b| a.1.total_cmp(&b.1));
        let (_, end, size) = *rows.last().unwrap();
        let mut cursor = rows[0].1;
        let gap =
            (end + size - cursor - rows.iter().map(|r| r.2).sum::<f32>()) / (rows.len() - 1) as f32;
        self.checkpoint();
        for &(i, pos, len) in &rows[..rows.len() - 1] {
            let delta = cursor - pos;
            let (dx, dy) = if vertical { (0., delta) } else { (delta, 0.) };
            self.project.layers[i].translate(dx, dy);
            cursor += len + gap;
        }
        self.rebuild();
        self.message = format!("Distributed · {gap:.1} px gap");
    }
}
#[test]
fn probe_368_distribute() {
    let mut s = Studio::new();
    s.select(0);
    s.toggle(1);
    s.toggle(2);
    for (i, x) in [0., 120., 200.].into_iter().enumerate() {
        s.project.layers[i] = Layer::new("Block", [x, 10., 30., 10.], "#eeeeee");
    }
    s.distribute(false);
    assert_eq!(s.project.layers[1].x, 100.);
    s.restore(true);
    assert_eq!(s.project.layers[1].x, 120.);
    measure(368, "distribute_layers", || s.distribute(false));
}

impl Studio {
    pub fn auto_stack(&mut self, column: bool) {
        if self.selection.len() < 2
            || self
                .selection
                .iter()
                .any(|&i| !self.project.layers[i].groups.is_empty())
        {
            self.message = "Select at least two ungrouped layers".into();
            return;
        }
        let id = self.project.free_group();
        self.checkpoint();
        for &i in &self.selection {
            self.project.layers[i].groups.push(id);
        }
        self.project.stacks.insert(
            id,
            Stack {
                column,
                gap: self.gap.round().clamp(0., 200.) as u16,
            },
        );
        self.rebuild();
        self.message = "Live stack created · edit gap in inspector".into();
    }
}
#[test]
fn probe_369_auto_stack() {
    let mut s = Studio::new();
    s.select(4);
    s.toggle(5);
    s.gap = 7.;
    let initial = s.project.source();
    s.auto_stack(true);
    let l = &s.project.layers[4];
    assert_eq!(s.project.layers[5].y, l.y + l.h + 7.);
    assert_eq!(s.undo.len(), 1);
    s.restore(true);
    assert_eq!(initial, s.project.source());
    measure(369, "stack_reflow", || {
        s.auto_stack(false);
        s.restore(true)
    });
}

impl Studio {
    pub fn insert_component(&mut self, key: &str) {
        if self.project.layers.len() > 126 {
            self.message = "128 layer limit".into();
            return;
        }
        let t = canto_canvas::shadcn::DARK;
        let (name, label, bg, fg, w, h) = match key {
            "1" => ("Button", "Continue", t.primary, t.on_primary, 136., 40.),
            "2" => ("Badge", "Published", t.secondary, t.success, 100., 28.),
            "3" => ("Alert", "Check your details", t.card, t.danger, 212., 56.),
            _ => return,
        };
        let [bw, bh] = self.project.boards[0];
        let (x, y) = ((bw as f32 - w) * 0.5, (bh as f32 - h) * 0.5);
        let mut panel = Layer::new(name, [x, y, w, h], &format!("#{bg}"));
        panel.radius = if key == "2" { 14. } else { 8. };
        let mut title = Layer::label(
            "Label",
            [x + 12., y + 0.5 * h - 10., w - 24., 20.],
            14.,
            label,
        );
        title.color = format!("#{fg}");
        let id = self.project.free_group();
        panel.groups.push(id);
        title.groups.push(id);
        self.checkpoint();
        self.project.layers.extend([panel, title]);
        self.pick_group(id);
        self.rebuild();
        self.message = format!("Inserted {name} · editable shadcn layers");
    }
}
#[test]
fn probe_370_components() {
    let mut s = Studio::new();
    let n = s.project.layers.len();
    for key in ["1", "2", "3"] {
        s.insert_component(key);
        assert_eq!(s.selection.len(), 2);
        s.project.view().unwrap();
        s.restore(true);
        assert_eq!(s.project.layers.len(), n);
    }
    measure(370, "insert_and_undo", || {
        s.insert_component("1");
        s.restore(true)
    });
}
