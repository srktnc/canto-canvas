//! Group paths preserve paint order. Only a leaf group can own a live stack.
use super::*;
use std::collections::{BTreeMap, BTreeSet};

impl Project {
    pub fn validate_structure(&self) -> Result<(), String> {
        if !(1..=8).contains(&self.boards.len())
            || self
                .boards
                .iter()
                .flatten()
                .any(|v| !(100..=4096).contains(v))
        {
            return Err("Use 1–8 artboards between 100 and 4096 px".into());
        }
        let mut links = BTreeMap::new();
        let mut parents = BTreeMap::new();
        for layer in &self.layers {
            if let Some(id) = layer.link
                && (id == 0
                    || links
                        .insert(id, layer)
                        .is_some_and(|other| !layer.matches_appearance(other)))
            {
                return Err(format!(
                    "Check matching layer types and styles for link {id}"
                ));
            }
            if layer.groups.len() > 8 {
                return Err("Maximum group depth is 8".into());
            }
            let mut parent = 0;
            for &id in &layer.groups {
                if id == 0
                    || self.stacks.contains_key(&parent)
                    || parents.insert(id, parent).is_some_and(|p| p != parent)
                {
                    return Err("Invalid group ancestry or non-leaf stack".into());
                }
                parent = id;
            }
        }
        if self
            .stacks
            .iter()
            .any(|(id, s)| !parents.contains_key(id) || s.gap > 200)
        {
            return Err("Stack needs a group and a gap of 0–200".into());
        }
        Ok(())
    }
    pub fn free_group(&self) -> u32 {
        let used: BTreeSet<_> = self
            .layers
            .iter()
            .flat_map(|l| l.groups.iter().copied())
            .collect();
        (1..).find(|n| !used.contains(n)).unwrap()
    }
    pub fn reflow(&mut self) {
        // Place at base positions, carrying every animation offset along.
        let mut cursors = BTreeMap::new();
        for layer in &mut self.layers {
            let Some(group) = layer.groups.last() else {
                continue;
            };
            let Some(stack) = self.stacks.get(group) else {
                continue;
            };
            let (x, y) = cursors.entry(*group).or_insert((layer.x, layer.y));
            layer.translate(*x - layer.x, *y - layer.y);
            if stack.column {
                *y += layer.h + stack.gap as f32
            } else {
                *x += layer.w + stack.gap as f32
            }
        }
    }
}

impl Studio {
    pub fn board_size(&self) -> (f32, f32) {
        let [w, h] = self.project.boards[self.board_index];
        (w.into(), h.into())
    }
    pub fn cycle_board(&mut self) {
        self.board_index = (self.board_index + 1) % self.project.boards.len();
        self.fit();
    }
    pub fn members(&self, group: u32) -> BTreeSet<usize> {
        self.project
            .layers
            .iter()
            .enumerate()
            .filter_map(|(i, l)| l.groups.contains(&group).then_some(i))
            .collect()
    }
    pub fn selected_group(&self) -> Option<u32> {
        self.project.layers[self.selected]
            .groups
            .iter()
            .copied()
            .find(|&id| self.members(id) == self.selection)
    }
    pub fn pick_group(&mut self, group: u32) {
        self.selection = self.members(group);
        self.make_primary(*self.selection.first().unwrap());
    }
    pub fn group(&mut self) {
        // Wrap whole existing groups even when the selection meets one child.
        let mut members = self.selection.clone();
        for &i in &self.selection {
            if let Some(&outer) = self.project.layers[i].groups.first() {
                members.extend(self.members(outer));
            }
        }
        if members
            .iter()
            .any(|&i| self.project.layers[i].groups.len() >= 8)
        {
            self.message = "Maximum group depth is 8".into();
            return;
        }
        self.checkpoint();
        let id = self.project.free_group();
        for &i in &members {
            self.project.layers[i].groups.insert(0, id);
        }
        self.selection = members;
        self.message = format!("Group {id} added to Library");
        self.rebuild();
    }
    pub fn ungroup(&mut self) {
        let Some(id) = self
            .selected_group()
            .or_else(|| self.project.layers[self.selected].groups.last().copied())
        else {
            return;
        };
        self.checkpoint();
        for layer in &mut self.project.layers {
            layer.groups.retain(|&g| g != id);
        }
        self.project.stacks.remove(&id);
        self.rebuild();
    }
    pub fn stack(&mut self, column: bool) {
        let Some(id) = self.selected_group() else {
            return;
        };
        if self
            .selection
            .iter()
            .any(|&i| self.project.layers[i].groups.last() != Some(&id))
        {
            self.message = "Auto layout requires a group without subgroups".into();
            return;
        }
        self.checkpoint();
        if self
            .project
            .stacks
            .get(&id)
            .is_some_and(|s| s.column == column)
        {
            self.project.stacks.remove(&id);
        } else {
            self.project.stacks.insert(
                id,
                Stack {
                    column,
                    gap: self.gap as u16,
                },
            );
        }
        self.rebuild();
    }

    pub fn snap_delta(&mut self, x: f32, y: f32) -> (f32, f32) {
        self.guides = [None; 2];
        let mut delta = [x.round(), y.round()];
        if !self.snap || self.originals.is_empty() {
            return (delta[0], delta[1]);
        }
        let mut best = [4. / self.zoom; 2];
        let (width, height) = self.board_size();
        let r = self
            .originals
            .iter()
            .map(|(_, r)| *r)
            .reduce(union)
            .unwrap();
        let targets = std::iter::once(Rect::new(0., 0., width, height)).chain(
            self.project
                .layers
                .iter()
                .enumerate()
                .filter(|(i, l)| !l.hidden && !self.selection.contains(i))
                .map(|(_, l)| l.bounds(self.time)),
        );
        for other in targets {
            for (axis, (a, size, b, span, d)) in [
                (r.x, r.w, other.x, other.w, x),
                (r.y, r.h, other.y, other.h, y),
            ]
            .into_iter()
            .enumerate()
            {
                for edge in [a, a + size / 2., a + size] {
                    for target in [b, b + span / 2., b + span] {
                        let error = (target - edge - d).abs();
                        if error < best[axis] {
                            best[axis] = error;
                            delta[axis] = target - edge;
                            self.guides[axis] = Some(target);
                        }
                    }
                }
            }
        }
        (delta[0], delta[1])
    }
}

pub fn union(a: Rect, b: Rect) -> Rect {
    let x = a.x.min(b.x);
    let y = a.y.min(b.y);
    Rect::new(
        x,
        y,
        (a.x + a.w).max(b.x + b.w) - x,
        (a.y + a.h).max(b.y + b.h) - y,
    )
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn group_copy_remaps_children_and_live_stack() {
        let mut s = Studio::new();
        s.select(4);
        s.toggle(5);
        s.group();
        let inner = s.selected_group().unwrap();
        s.stack(true);
        s.project.layers[4].h = 49.;
        s.rebuild();
        assert_eq!(s.project.layers[5].y, 32. + 49. + 12.);
        s.toggle(6);
        s.group();
        let outer = s.selected_group().unwrap();
        s.pick_group(inner);
        assert_eq!(s.selection.len(), 2);
        s.pick_group(outer);
        s.duplicate();
        assert_eq!(s.selection.len(), 3);
        assert_eq!(s.project.stacks.len(), 2);
        let copy = &s.project.layers[7].groups;
        assert_eq!(copy.len(), 2);
        assert!(copy.iter().all(|id| *id != inner && *id != outer));
        let (xml, css) = s.project.source();
        let restored = Project::from_sources(&xml, &css).unwrap();
        assert_eq!(restored.layers[7].groups, *copy);
        assert_eq!(restored.stacks, s.project.stacks);
        assert_eq!(restored.source(), (xml, css));
        s.ungroup();
        assert_eq!(s.project.layers[7].groups.len(), 1);
        s.remove_selection();
        assert_eq!(s.project.stacks.len(), 1);
        s.restore(true);
        assert_eq!(s.project.stacks.len(), 2);
    }
    #[test]
    fn snap_measures_moving_selection_in_screen_pixels() {
        let mut s = Studio::new();
        s.originals = vec![(0, s.group_bounds())];
        let dx = 640. - 376. - 168.;
        assert_eq!(s.snap_delta(dx - 3., 0.).0, dx);
        assert_eq!(s.guides[0], Some(640.));
        s.zoom = 2.;
        assert_eq!(s.snap_delta(dx - 3., 0.).0, dx - 3.);
        assert_eq!(s.guides[0], None);
        s.snap = false;
        assert_eq!(s.snap_delta(dx - 1., 0.).0, dx - 1.);
    }
    #[test]
    fn rejects_cycles_duplicate_parent_and_out_of_range_board() {
        let mut p = Project::default();
        p.layers[0].groups = vec![1, 2, 1];
        assert!(p.view().is_err());
        p.layers[0].groups = vec![1, 2];
        p.layers[1].groups = vec![2];
        assert!(p.view().is_err());
        p.layers[1].groups.clear();
        p.boards[0][1] = 0;
        assert!(p.view().is_err());
    }
}
