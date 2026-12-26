//! Frame-driven CSS keyframe events. Drain after drawing or calling [Ui::advance_animations].
use super::{Duration, Element, Ui};
use crate::keyframes::Phase;
use std::collections::{BTreeMap, VecDeque};

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum AnimationKind {
    Start,
    Iteration,
    End,
    Cancel,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct AnimationEvent {
    /// Preorder index in [Ui::elements], including anonymous elements.
    pub index: usize,
    /// Zero-based position in the element's CSS animation list.
    pub slot: usize,
    pub name: String,
    pub kind: AnimationKind,
    /// Zero-based cycle. A fractional final cycle retains its own index.
    pub iteration: u64,
}

const CAPACITY: usize = 256;

#[derive(Default)]
pub(super) struct Playback {
    pub reduced: bool,
    pub has_frame: bool,
    offsets: BTreeMap<usize, f64>,
    tracks: BTreeMap<usize, Vec<(String, Phase)>>,
    events: VecDeque<AnimationEvent>,
    cancelled: bool,
}
impl Playback {
    fn emit(&mut self, index: usize, slot: usize, name: &str, kind: AnimationKind, iteration: u64) {
        if self.events.len() == CAPACITY {
            self.events.pop_front();
        }
        self.events.push_back(AnimationEvent {
            index,
            slot,
            name: name.into(),
            kind,
            iteration,
        });
    }
    pub fn changed(&mut self, elements: &[Element]) {
        if self.tracks.is_empty() {
            return;
        }
        let removed: Vec<_> = self
            .tracks
            .iter()
            .filter_map(|(&i, tracks)| {
                elements[i]
                    .style
                    .animation
                    .names()
                    .ne(tracks.iter().map(|t| t.0.as_str()))
                    .then_some(i)
            })
            .collect();
        for i in removed {
            self.interrupt(i);
        }
    }
    fn interrupt(&mut self, index: usize) {
        self.offsets.remove(&index);
        if let Some(tracks) = self.tracks.remove(&index) {
            for (slot, (name, phase)) in tracks.into_iter().enumerate() {
                if let Phase::Active(n) = phase {
                    self.emit(index, slot, &name, AnimationKind::Cancel, n);
                }
            }
        }
    }
    fn reset(&mut self) {
        while let Some((&index, _)) = self.tracks.first_key_value() {
            self.interrupt(index);
        }
        self.cancelled = false;
        self.has_frame = false;
    }
    pub fn sample(&mut self, index: usize, el: &mut Element, elapsed: f64, running: &mut bool) {
        if self.cancelled || el.style.animation.names().next().is_none() {
            return;
        }
        // A class applied after the first frame starts its own local clock.
        // Initial tracks use absolute draw_at time, including deterministic seeks.
        if self.has_frame && !self.reduced && !self.tracks.contains_key(&index) {
            self.offsets.insert(index, elapsed);
        }
        let local = elapsed - self.offsets.get(&index).copied().unwrap_or(0.);
        el.style.animation.sample(
            local,
            el.progress,
            self.reduced,
            &mut el.visual,
            running,
            |slot, name, phase| {
                let tracks = self.tracks.entry(index).or_default();
                if tracks.len() == slot {
                    tracks.push((name.into(), Phase::Waiting));
                }
                let last = std::mem::replace(&mut tracks[slot].1, phase);
                if last == phase {
                    return;
                }
                let current = match phase {
                    Phase::Waiting => {
                        if let Phase::Active(n) = last {
                            self.emit(index, slot, name, AnimationKind::Cancel, n);
                        }
                        return;
                    }
                    Phase::Active(n) | Phase::Finished(n) => n,
                };
                let previous = match last {
                    Phase::Active(n) => n,
                    Phase::Waiting | Phase::Finished(_) => {
                        self.emit(index, slot, name, AnimationKind::Start, 0);
                        0
                    }
                };
                // Keep work bounded for long sleeps and nanosecond periods.
                for n in previous
                    .max(current.saturating_sub(CAPACITY as u64))
                    .saturating_add(1)..=current
                {
                    self.emit(index, slot, name, AnimationKind::Iteration, n);
                }
                if matches!(phase, Phase::Finished(_)) {
                    self.emit(index, slot, name, AnimationKind::End, current);
                }
            },
        );
    }
}
impl Ui {
    /// Advance the same frame clock as draw_at without requiring a GPU.
    pub fn advance_animations(&mut self, elapsed: Duration) {
        self.update(elapsed.as_secs_f64());
    }
    /// Take pending events. The newest 256 are retained if the consumer falls behind.
    pub fn drain_animation_events(&mut self) -> impl Iterator<Item = AnimationEvent> + '_ {
        self.playback.events.drain(..)
    }
    /// Cancel active keyframes and restore underlying styles on the next frame.
    /// CSS transitions remain independent. Use restart_animations to resume.
    pub fn cancel_animations(&mut self) {
        self.playback.reset();
        self.playback.cancelled = true;
        self.running = true;
    }
    /// Replay keyframes on the next draw, preserving state transitions.
    pub fn restart_animations(&mut self) {
        self.playback.reset();
        self.animation_start = None;
        self.running = true;
    }
    /// Snap transitions and smooth scrolling. Finite animations honor their
    /// final fill state. Infinite, paused and scroll-driven tracks are skipped.
    pub fn set_reduced_motion(&mut self, reduced: bool) {
        if self.playback.reduced != reduced {
            let cancelled = self.playback.cancelled;
            self.restart_animations();
            self.playback.cancelled = cancelled;
            self.playback.reduced = reduced;
        }
    }
    pub fn reduced_motion(&self) -> bool {
        self.playback.reduced
    }
}

#[cfg(test)]
mod tests {
    use super::{AnimationKind::*, *};
    const CSS: &str = "@keyframes fade{from{opacity:0}to{opacity:1}}";
    fn view(options: &str) -> Ui {
        Ui::parse("<Box/>", &format!("{CSS} Box{{animation:fade {options}}}")).unwrap()
    }
    #[test]
    fn delayed_fractional_and_skipped_frames() {
        let mut ui = view("1s 250ms linear 2.5 forwards");
        ui.update(0.);
        assert_eq!(ui.drain_animation_events().count(), 0);
        ui.update(2.75);
        ui.update(3.);
        assert_eq!(
            ui.drain_animation_events()
                .map(|e| (e.kind, e.iteration))
                .collect::<Vec<_>>(),
            [(Start, 0), (Iteration, 1), (Iteration, 2), (End, 2)]
        );
        assert_eq!(ui.elements[0].visual.opacity, 0.5);
        assert_eq!(ui.scene_stats().transforms, 0);
    }
    #[test]
    fn interruption_and_motion_preference() {
        let mut ui = view("1s linear infinite");
        ui.update(0.25);
        ui.restart_animations();
        ui.update(10.);
        ui.cancel_animations();
        ui.update(11.);
        assert_eq!(
            ui.drain_animation_events()
                .map(|e| e.kind)
                .collect::<Vec<_>>(),
            [Start, Cancel, Start, Cancel]
        );
        assert!(!ui.animating());
        assert_eq!(ui.elements[0].visual.opacity, 1.);
        ui.restart_animations();
        ui.update(12.);
        ui.set_reduced_motion(true);
        ui.update(13.);
        assert!(!ui.animating());
        assert_eq!(
            ui.drain_animation_events()
                .map(|e| e.kind)
                .collect::<Vec<_>>(),
            [Start, Cancel]
        );
        let mut ui = view("1s linear reverse forwards");
        ui.set_reduced_motion(true);
        ui.update(0.);
        assert_eq!(ui.elements[0].visual.opacity, 0.);
        assert!(!ui.animating());
    }
    #[test]
    fn class_changes_start_a_local_clock_and_interrupt_running_tracks() {
        let mut ui = Ui::parse(
            "<Box id='b'/>",
            &format!("{CSS} .on{{animation:fade 1s linear}}"),
        )
        .unwrap();
        ui.layout(100., 100.);
        ui.update(12.);
        assert!(ui.set_class("b", "on"));
        ui.update(14.);
        ui.update(14.5);
        assert_eq!(ui.elements[0].visual.opacity, 0.5);
        assert!(ui.set_class("b", ""));
        ui.update(14.6);
        assert_eq!(
            ui.drain_animation_events()
                .map(|e| e.kind)
                .collect::<Vec<_>>(),
            [Start, Cancel]
        );
        assert_eq!(ui.elements[0].visual.opacity, 1.);
    }
    #[test]
    fn queue_is_bounded_across_large_clock_jumps() {
        let mut ui = view("1ms linear infinite");
        ui.advance_animations(Duration::from_secs(86_400));
        let events = ui.drain_animation_events().collect::<Vec<_>>();
        assert_eq!(events.len(), CAPACITY);
        assert_eq!(events.last().unwrap().iteration, 86_400_000);
    }
}
