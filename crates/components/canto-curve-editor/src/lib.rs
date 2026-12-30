use canto_animation::Timeline;
use canto_paint::{Paint, Path, Rect};
use canto_primitives::Panel;
fn contains(r: Rect, (x, y): (f32, f32)) -> bool {
    x >= r.x && y >= r.y && x < r.x + r.w && y < r.y + r.h
}

/// Interactive scalar timeline. Set the visible rectangle in seconds and values.
pub struct CurveEditor {
    pub track: Timeline,
    pub view: Rect,
    pub time: f32,
    pub selected: Option<usize>,
    pub snap: Option<f32>,
}
impl CurveEditor {
    pub fn new(track: Timeline, view: Rect) -> Self {
        Self {
            track,
            view,
            time: view.x,
            selected: None,
            snap: None,
        }
    }
    pub fn insert(&mut self, value: f32, easing: &str) -> Result<(), String> {
        self.selected = Some(self.track.insert(self.time, value, easing)?);
        Ok(())
    }
    pub fn remove_selected(&mut self) -> bool {
        self.selected.take().is_some_and(|i| self.track.remove(i))
    }
    fn snapped(&self, t: f32) -> f32 {
        match self.snap {
            Some(s) if s.is_finite() && s > 0. => (t / s).round() * s,
            _ => t,
        }
        .clamp(self.view.x, self.view.x + self.view.w)
    }
    /// Empty space seeks. Drag a point to retime and edit its value.
    pub fn draw(&mut self, p: &mut impl Panel, id: u64, r: Rect) -> bool {
        let theme = p.theme();
        let v = self.view;
        if ![v.x, v.y, v.w, v.h, v.x + v.w, v.y + v.h]
            .iter()
            .all(|x| x.is_finite())
            || v.w <= 0.
            || v.h <= 0.
            || r.w < 32.
            || r.h < 32.
        {
            return false;
        }
        let plot = r.inset(9.);
        let x = |time: f32| plot.x + plot.w * (time - v.x) / v.w;
        let y = |value: f32| plot.y + plot.h * (1. - (value - v.y) / v.h);
        let mut changed = false;
        p.hit((id, 0), r);
        let (px, py) = p.input().pointer;
        if let Some((key, part)) = p.input().drag
            && key == id
        {
            let t = self.snapped(v.x + v.w * ((px - plot.x) / plot.w).clamp(0., 1.));
            if part == 0 {
                changed = self.time != t;
                self.time = t;
            } else if part <= self.track.points().len() {
                self.selected = Some(part - 1);
                let value = v.y + v.h * (1. - (py - plot.y) / plot.h).clamp(0., 1.);
                if p.input().pressed_at != (px, py) {
                    changed = self.track.move_key(part - 1, t, value);
                }
            }
        }
        p.fill(r, 8., theme.surface);
        p.canvas().vg.save();
        p.canvas().vg.intersect_scissor(r.x, r.y, r.w, r.h);
        for i in 1..4 {
            p.fill(
                Rect::new(plot.x, plot.y + i as f32 * plot.h / 4., plot.w, 1.),
                0.,
                theme.hover,
            );
        }
        let mut path = Path::new();
        let samples = (plot.w.ceil() as usize).clamp(2, 2048);
        for i in 0..=samples {
            let t = v.x + v.w * i as f32 / samples as f32;
            let val = self.track.sample(t);
            if i == 0 {
                path.move_to(x(t), y(val))
            } else {
                path.line_to(x(t), y(val))
            }
        }
        p.canvas()
            .vg
            .stroke_path(&path, &Paint::color(theme.accent).with_line_width(2.));
        p.fill(
            Rect::new(x(self.time) - 0.75, plot.y, 1.5, plot.h),
            0.,
            theme.muted,
        );
        for (i, (time, value)) in self.track.points().enumerate() {
            let (a, b) = (x(time), y(value));
            if !contains(plot.inset(-1.), (a, b)) {
                continue;
            }
            let key = (id, i + 1);
            let hit = Rect::new(a - 7., b - 7., 14., 14.);
            if p.hit(key, hit) {
                self.selected = Some(i)
            }
            let active = self.selected == Some(i) || p.hot(key, hit);
            p.canvas().dot(
                a,
                b,
                if active { 6. } else { 4. },
                if active { theme.ink } else { theme.accent },
            );
        }
        p.canvas().vg.restore();
        changed
    }
}
#[test]
fn edit_preserves_order_and_easing() {
    let mut t = Timeline::default();
    t.key(0., 0., "linear").unwrap();
    t.key(2., 1., "linear").unwrap();
    let mut e = CurveEditor::new(t, Rect::new(0., 0., 2., 1.));
    e.snap = Some(0.25);
    e.time = e.snapped(0.97);
    e.insert(0.4, "step-start").unwrap();
    assert_eq!(e.selected, Some(1));
    assert!(!e.track.move_key(1, 2., 0.7));
    assert!(e.track.move_key(1, 1.25, 0.7));
    assert_eq!(e.track.sample(1.5), 1.);
    assert!(e.track.set_easing(1, "bad").is_err());
    assert!(e.remove_selected());
    assert_eq!(e.track.sample(1.), 0.5);
}

/// Scalar channels with independent value ranges, one shared playhead and
/// one selectable key per channel. Keep each widget ID stable across frames.
#[derive(Default)]
pub struct TrackEditor {
    pub channels: Vec<(u64, CurveEditor)>,
    pub time: f32,
}
impl TrackEditor {
    pub fn values(&self) -> impl Iterator<Item = (u64, f32)> + '_ {
        self.channels
            .iter()
            .map(|(id, c)| (*id, c.track.sample(self.time)))
    }
    /// Shift selected keys together. Reject the entire edit if a key would
    /// cross a neighbour, leave the visible interval or change no time.
    pub fn retime(&mut self, delta: f32) -> bool {
        if !delta.is_finite() || delta == 0. {
            return false;
        }
        let mut edits = Vec::new();
        for (i, (_, channel)) in self.channels.iter().enumerate() {
            let Some(key) = channel.selected else {
                continue;
            };
            let Some((t, v)) = channel.track.points().nth(key) else {
                return false;
            };
            let next = t + delta;
            let mut candidate = channel.track.clone();
            if !(channel.view.x..=channel.view.x + channel.view.w).contains(&next)
                || !candidate.move_key(key, next, v)
            {
                return false;
            }
            edits.push((i, candidate));
        }
        if edits.is_empty() {
            return false;
        }
        for (i, track) in edits {
            self.channels[i].1.track = track;
        }
        true
    }
    /// Draw equal-height lanes. Shift-click adds a key from another lane.
    pub fn draw(&mut self, p: &mut impl Panel, area: Rect) -> bool {
        if self.channels.is_empty() {
            return false;
        }
        let h = area.h / self.channels.len() as f32;
        if h < 32. {
            return false;
        }
        if !p.input().shift
            && let Some((id, part)) = p.input().drag.or(p.input().click)
            && part > 0
            && self.channels.iter().any(|(key, _)| *key == id)
        {
            for (key, c) in &mut self.channels {
                if *key != id {
                    c.selected = None;
                }
            }
        }
        let mut changed = false;
        // Render the scrubbed lane first so all playheads agree this frame.
        let start = p
            .input()
            .drag
            .and_then(|(id, _)| self.channels.iter().position(|(k, _)| *k == id))
            .unwrap_or(0);
        for i in (start..self.channels.len()).chain(0..start) {
            let (id, c) = &mut self.channels[i];
            c.time = self.time;
            let row = Rect::new(area.x, area.y + i as f32 * h, area.w, h);
            changed |= c.draw(p, *id, row);
            self.time = c.time;
        }
        changed
    }
}
#[test]
fn retiming_multiple_tracks_is_atomic() {
    let mut tracks = TrackEditor {
        time: 1.,
        ..Default::default()
    };
    for (id, end) in [(1, 3.), (2, 2.)] {
        let mut t = Timeline::default();
        t.key(0., 0., "linear").unwrap();
        t.key(1., 1., "step-start").unwrap();
        t.key(end, 2., "linear").unwrap();
        let mut c = CurveEditor::new(t, Rect::new(0., 0., 3., 2.));
        c.selected = Some(1);
        tracks.channels.push((id, c));
    }
    assert!(!tracks.retime(1.));
    assert_eq!(tracks.channels[0].1.track.points().nth(1), Some((1., 1.)));
    assert!(tracks.retime(-0.5));
    assert_eq!(tracks.values().collect::<Vec<_>>(), [(1, 2.), (2, 2.)]);
}

impl TrackEditor {
    /// Copy each selected key to the shared playhead, preserving its outgoing
    /// interpolation on the original. The inserted keys use the supplied easing.
    /// A collision or invalid view cancels the whole group.
    pub fn duplicate_at_playhead(&mut self, easing: &str) -> Result<usize, String> {
        let mut drafts = Vec::new();
        for (i, (_, curve)) in self.channels.iter().enumerate() {
            let Some(key) = curve.selected else { continue };
            if !(curve.view.x..=curve.view.x + curve.view.w).contains(&self.time) {
                return Err("playhead outside channel".into());
            }
            let (_, value) = curve.track.points().nth(key).ok_or("stale key")?;
            let mut track = curve.track.clone();
            let inserted = track.insert(self.time, value, easing)?;
            drafts.push((i, track, inserted));
        }
        let count = drafts.len();
        for (i, track, key) in drafts {
            let channel = &mut self.channels[i].1;
            channel.track = track;
            channel.time = self.time;
            channel.selected = Some(key);
        }
        Ok(count)
    }
}
#[test]
fn duplicating_into_a_collision_preserves_all_channels() {
    let mut tracks = TrackEditor {
        time: 1.,
        ..Default::default()
    };
    for i in 0..2 {
        let mut t = Timeline::default();
        t.key(i as f32, 0.5, "linear").unwrap();
        let mut c = CurveEditor::new(t, Rect::new(0., 0., 2., 1.));
        c.selected = Some(0);
        tracks.channels.push((i, c));
    }
    assert!(tracks.duplicate_at_playhead("linear").is_err());
    assert_eq!(tracks.channels[0].1.track.points().len(), 1);
    tracks.time = 0.5;
    assert_eq!(tracks.duplicate_at_playhead("linear").unwrap(), 2);
    assert_eq!(tracks.channels[1].1.track.sample(0.5), 0.5);
}
