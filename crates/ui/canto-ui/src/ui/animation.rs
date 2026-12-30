//! Frame-driven CSS keyframe events. Drain after drawing or calling [Ui::advance_animations].
use super::{Duration, Element, Ui};
use crate::keyframes::Phase;
use std::{collections::VecDeque, rc::Rc};

pub use canto_events::{AnimationEvent, AnimationKind};

const CAPACITY: usize = 256;

#[derive(Default)]
struct Tracks {
    offset: f64,
    slots: Vec<(Rc<str>, Phase)>,
}
#[derive(Default)]
pub(super) struct Playback {
    pub reduced: bool,
    pub has_frame: bool,
    // Element indices are stable for the lifetime of the retained tree.
    tracks: Vec<Tracks>,
    events: VecDeque<AnimationEvent>,
    cancelled: bool,
    // Indexed by the position in Ui::active. Each entry points at itself
    // or an earlier element sampled on the same frame.
    sources: Vec<usize>,
    regroup: bool,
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
        self.sources.clear();
        self.regroup = true;
        for (i, el) in elements.iter().enumerate().take(self.tracks.len()) {
            let slots = &self.tracks[i].slots;
            if !slots.is_empty()
                && el
                    .style
                    .animation
                    .names()
                    .ne(slots.iter().map(|t| t.0.as_ref()))
            {
                self.interrupt(i)
            }
        }
    }
    // Build only after the first independent sample has initialized local
    // offsets and motion state. Limit comparisons for heterogeneous scenes.
    pub(super) fn group_clocks(&mut self, active: &[usize], elements: &[Element]) {
        if !std::mem::take(&mut self.regroup) || self.cancelled || self.reduced || active.len() < 16
        {
            return;
        }
        let mut leaders = [0usize; 8];
        let mut used = 0;
        for &i in active {
            let s = &elements[i].style;
            let mut source = i;
            if s.animation.local_clocks()
                && s.transitions.immediate()
                && s.layout_transition.seconds == 0.
                && s.path.is_empty()
                && [s.active, s.focus, s.hover, s.checked]
                    .iter()
                    .all(|p| *p == Default::default())
            {
                if let Some(&j) = leaders[..used].iter().find(|&&j| {
                    let other = &elements[j].style;
                    self.tracks[j].offset == self.tracks[i].offset
                        && other.base == s.base
                        && other.animation.same_clock(&s.animation)
                }) {
                    source = j;
                } else if used < leaders.len() {
                    leaders[used] = i;
                    used += 1;
                }
            }
            self.sources.push(source);
        }
    }
    pub(super) fn source(&self, at: usize, index: usize) -> Option<usize> {
        let &leader = self.sources.get(at)?;
        // A phase boundary needs independent event dispatch in preorder.
        if leader == index {
            return None;
        }
        let from = &self.tracks[leader].slots;
        let to = &self.tracks[index].slots;
        (from.len() == to.len() && from.iter().zip(to).all(|(a, b)| a.1 == b.1)).then_some(leader)
    }
    fn interrupt(&mut self, index: usize) {
        let old = std::mem::take(&mut self.tracks[index]);
        for (slot, (name, phase)) in old.slots.into_iter().enumerate() {
            if let Phase::Active(n) = phase {
                self.emit(index, slot, &name, AnimationKind::Cancel, n);
            }
        }
    }
    fn reset(&mut self) {
        for index in 0..self.tracks.len() {
            self.interrupt(index);
        }
        self.tracks.clear();
        self.sources.clear();
        self.regroup = true;
        self.cancelled = false;
        self.has_frame = false;
    }
    pub fn sample(
        &mut self,
        index: usize,
        el: &mut Element,
        elapsed: f64,
        root_scroll: [f32; 3],
        running: &mut bool,
    ) {
        if self.cancelled || el.style.animation.names().next().is_none() {
            return;
        }
        // A class applied after the first frame starts its own local clock.
        // Initial tracks use absolute draw_at time, including deterministic seeks.
        if index >= self.tracks.len() {
            self.tracks.resize_with(index + 1, Tracks::default);
        }
        let track = &mut self.tracks[index];
        if !self.reduced && track.slots.is_empty() {
            if self.has_frame {
                track.offset = elapsed;
            }
            // Track count is fixed until changed() interrupts this list.
            track.slots.reserve_exact(el.style.animation.names().len());
        }
        let local = elapsed - track.offset;
        el.style.animation.sample(
            local,
            [el.progress, el.scroll_progress([0.; 3]), root_scroll],
            self.reduced,
            &mut el.visual,
            running,
            |slot, name, phase| {
                let tracks = &mut self.tracks[index].slots;
                if tracks.len() == slot {
                    tracks.push((Rc::clone(name), Phase::Waiting));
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

impl Ui {
    /// Snapshot a laid-out tree of solid boxes for autonomous GPU interpolation.
    /// Recompile after style/layout changes. Use draw_at for other views or
    /// when the application needs animation callbacks or moving hit targets.
    pub fn gpu_keyframes(
        &self,
        gpu: &crate::window::Gpu,
        format: wgpu::TextureFormat,
    ) -> Result<crate::shader::KeyframeLayer, String> {
        if self.size.is_none() || self.reduced_motion() {
            return Err("lay out the view and enable motion before compiling".into());
        }
        let mut records = vec![];
        let mut stack = vec![0];
        while let Some(i) = stack.pop() {
            let e = &self.elements[i];
            let s = &e.style;
            if s.hidden || s.layout.display == taffy::Display::None {
                continue;
            }
            if !e.text.is_empty()
                || s.vector.is_some()
                || matches!(
                    e.tag.as_str(),
                    "Canvas" | "Image" | "Viewport3D" | "Slider" | "Button"
                )
                || s.computed.contains_key("offset-path")
                || s.computed.contains_key("offset")
                || s.computed.contains_key("transition")
                || s.layout.overflow.x != taffy::Overflow::Visible
                || s.layout.overflow.y != taffy::Overflow::Visible
            {
                return Err(format!("{} needs normal UI rendering", e.tag));
            }
            if !e.children.is_empty() {
                if s.base.transform != Default::default() || s.is_dynamic() || s.base.opacity != 1.
                {
                    return Err("GPU motion requires static untransformed parents".into());
                }
                stack.extend(e.children.iter().rev());
            }
            if e.bounds.w <= 0. || e.bounds.h <= 0. {
                continue;
            }
            if s.base.bg.a == 0.
                && s.animation.names().next().is_none()
                && s.decoration.empty(e.bounds)
            {
                continue;
            }
            let shape = s
                .decoration
                .solid_box(e.bounds, crate::paint::Color::white())
                .filter(|b| b.width == 0.)
                .ok_or("unsupported GPU decoration")?;
            records.push(s.animation.gpu_record(s.base, e.bounds, shape.radius)?);
        }
        crate::shader::KeyframeLayer::compile(gpu, format, &records)
    }
}

#[cfg(test)]
mod tests {
    use super::{AnimationKind::*, *};
    const CSS: &str = "@keyframes fade{from{opacity:0}to{opacity:1}}";
    fn view(options: &str) -> Ui {
        Ui::parse("<Box/>", &format!("{CSS} Box{{animation:fade {options}}}")).unwrap()
    }
    fn compare_frame(shared: &mut Ui, independent: &mut Ui, now: f64) {
        independent.playback.sources.clear();
        independent.update(now);
        shared.update(now);
        assert_eq!(shared.animating(), independent.animating());
        assert_eq!(
            shared.drain_animation_events().collect::<Vec<_>>(),
            independent.drain_animation_events().collect::<Vec<_>>()
        );
        for (a, b) in shared.elements.iter().zip(&independent.elements) {
            assert_eq!(a.visual, b.visual);
            assert_eq!(a.world, b.world);
        }
    }
    #[test]
    fn shared_tracks_match_independent_events_and_local_clocks() {
        let xml = format!(
            "<Row>{}<Box id='late'/></Row>",
            "<Box class='on'/><Box class='on reverse'/>".repeat(12)
        );
        let css = format!(
            "{CSS} Row{{flex-direction:row}}Box{{width:8px;height:16px}}
            .on{{animation:fade 1s 100ms linear 3.5 alternate forwards}}
            .reverse{{animation-direction:alternate-reverse}}"
        );
        let build = || {
            let mut ui = Ui::parse(&xml, &css).unwrap();
            ui.layout(256., 64.);
            ui
        };
        let (mut a, mut b) = (build(), build());
        compare_frame(&mut a, &mut b, 0.);
        assert_eq!(a.playback.source(2, 3), Some(1));
        assert_eq!(a.playback.source(3, 4), Some(2));
        for t in [0.05, 0.1, 0.3, 0.6] {
            compare_frame(&mut a, &mut b, t);
        }
        for ui in [&mut a, &mut b] {
            assert!(ui.set_class("late", "on"));
        }
        compare_frame(&mut a, &mut b, 0.7);
        assert_eq!(a.playback.source(24, 25), None);
        for t in [0.9, 1.1, 1.8, 3.2, 3.6, 4.4] {
            compare_frame(&mut a, &mut b, t);
        }
        for ui in [&mut a, &mut b] {
            ui.restart_animations();
        }
        compare_frame(&mut a, &mut b, 5.);
        assert_eq!(a.playback.source(24, 25), Some(1));
        compare_frame(&mut a, &mut b, 5.8);
        for ui in [&mut a, &mut b] {
            ui.set_reduced_motion(true);
        }
        compare_frame(&mut a, &mut b, 6.);
        assert!(a.playback.sources.is_empty());
        for ui in [&mut a, &mut b] {
            ui.set_reduced_motion(false);
        }
        compare_frame(&mut a, &mut b, 7.);
        compare_frame(&mut a, &mut b, 7.5);
        for ui in [&mut a, &mut b] {
            ui.cancel_animations();
        }
        compare_frame(&mut a, &mut b, 8.);
    }
    #[test]
    fn sharing_excludes_distinct_bases_interactions_and_multiple_tracks() {
        let xml = format!(
            "<Row>{}<Box class='dim'/><Box class='button' id='toggle'/><Box class='dual'/><Box class='slow'/></Row>",
            "<Box/>".repeat(16)
        );
        let css = "Box{animation:fade 1s linear infinite alternate}
            .dim{opacity:0.25}.button:checked{opacity:0.5}
            .dual{animation:fade 1s infinite,fade 2s infinite}
            .slow{animation-duration:5s}
            @keyframes fade{to{opacity:0}}";
        let build = || {
            let mut ui = Ui::parse(&xml, css).unwrap();
            ui.layout(256., 64.);
            ui
        };
        let (mut a, mut b) = (build(), build());
        compare_frame(&mut a, &mut b, 0.);
        assert_eq!(a.playback.source(15, 16), Some(1));
        for i in 17..=20 {
            assert_eq!(a.playback.source(i - 1, i), None);
        }
        for ui in [&mut a, &mut b] {
            ui.get_mut("toggle").unwrap().checked = true;
        }
        compare_frame(&mut a, &mut b, 0.5);
        compare_frame(&mut a, &mut b, 0.75);
        assert_eq!(a.elements[17].visual.opacity, 0.0625);
        assert_eq!(a.elements[18].visual.opacity, 0.125);
    }
    #[test]
    fn multi_track_sharing_checks_every_phase_and_excludes_scroll_timelines() {
        let xml = format!(
            "<Row>{}<Box class='scroll'/><Box class='scroll'/></Row>",
            "<Box/>".repeat(18)
        );
        let css=format!("{CSS} @keyframes slide{{from{{transform:translateX(0)}}to{{transform:translateX(12px)}}}}
            Box{{animation:slide 2s linear infinite alternate,fade 500ms 100ms linear 3 forwards}}
            .scroll{{animation-timeline:auto,scroll()}}");
        let build = || {
            let mut ui = Ui::parse(&xml, &css).unwrap();
            ui.layout(256., 64.);
            ui
        };
        let (mut a, mut b) = (build(), build());
        compare_frame(&mut a, &mut b, 0.);
        assert_eq!(a.playback.source(17, 18), Some(1));
        assert_eq!(a.playback.source(19, 20), None);
        for t in [0.05, 0.1, 0.25, 0.6, 1., 1.1, 1.6, 1.9, 2., 2.1, 6.4] {
            compare_frame(&mut a, &mut b, t);
        }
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

#[test]
fn focus_ink_border_and_shadow_can_reverse_without_jumping() {
    let mut ui=Ui::parse("<Root><Button id='go'>Go</Button></Root>", "Button{color:black;border:2px solid black;transition:color 1s linear,border-color 1s linear,box-shadow 1s linear}Button:focus{color:red;border-color:blue;box-shadow:0 4px 8px 2px black}").unwrap();
    let sample = |ui: &mut Ui, now: f64| {
        ui.try_layout(200., 100.).unwrap();
        ui.update(now);
        *ui.elements[1].motion.as_ref().unwrap().paint().unwrap()
    };
    let first = sample(&mut ui, 0.);
    ui.focus = Some(1);
    assert_eq!(sample(&mut ui, 1.), first);
    let half = sample(&mut ui, 1.5);
    assert_eq!(half.ink.r, 0.5);
    assert_eq!(half.border.unwrap().b, 0.5);
    let shadow = half.shadow.unwrap();
    assert_eq!(
        (shadow.y, shadow.blur, shadow.spread, shadow.ink.a),
        (2., 4., 1., 0.5)
    );
    ui.focus = None;
    assert!(sample(&mut ui, 1.5) == half);
    assert_eq!(sample(&mut ui, 2.).ink.r, 0.25);
    assert!(sample(&mut ui, 2.5) == first);
    ui.focus = Some(1);
    ui.set_reduced_motion(true);
    ui.try_layout(200., 100.).unwrap();
    ui.update(3.);
    assert!(ui.elements[1].motion.as_ref().unwrap().paint().is_none());
}

#[test]
#[ignore = "requires a GPU"]
fn focus_interpolation_repaints_cached_text_border_and_shadow() {
    use crate::{
        paint::Canvas,
        ui::{Damage, SurfaceCache},
        window::Gpu,
    };
    let (gpu, _) = Gpu::new(&wgpu::Instance::default(), None);
    let mut c = Canvas::new(&gpu);
    let mut cache = SurfaceCache::default();
    let mut ui=Ui::parse("<Root><Button id='go'>ABC</Button></Root>","Root{background:black;padding:16px}Button{width:96px;height:48px;color:black;font-size:24px;border:4px solid black;transition:color 1s linear,border-color 1s linear,box-shadow 1s linear}Button:focus{color:red;border-color:blue;box-shadow:0 0 0 10px lime}").unwrap();
    let mut capture = |ui: &mut Ui, ms| {
        let d = cache
            .render(&gpu, &mut c, ui, [128, 80], 1., Duration::from_millis(ms))
            .unwrap();
        let pixels = crate::snapshot::read_rgba(&gpu, cache.texture().unwrap()).unwrap();
        let channels: [u8; 3] = std::array::from_fn(|i| {
            pixels
                .as_chunks::<4>()
                .0
                .iter()
                .map(|p| p[i])
                .max()
                .unwrap()
        });
        (d, channels)
    };
    assert_eq!(capture(&mut ui, 0).1, [0; 3]);
    ui.focus = Some(1);
    capture(&mut ui, 1000);
    let (d, middle) = capture(&mut ui, 1500);
    assert_eq!(d, Damage::Full);
    let last = capture(&mut ui, 2000).1;
    for i in 0..3 {
        assert!(middle[i] > 0 && middle[i] < last[i], "{middle:?} {last:?}");
    }
    assert_eq!(capture(&mut ui, 2200).0, Damage::Clean);
}

#[test]
fn independent_scroll_axes_on_the_same_element() {
    let mut ui=Ui::parse("<Root><Box/></Root>","Root{overflow:auto}Box{width:200px;height:200px;animation:fade 1s linear,slide 1s linear;animation-timeline:scroll(x),scroll(block)}@keyframes fade{from{opacity:0}to{opacity:1}}@keyframes slide{to{transform:translateX(100px)}}").unwrap();
    ui.try_layout(100., 100.).unwrap();
    assert!(ui.scroll(50., 50., 25., 75.));
    ui.update(1.);
    assert_eq!(ui.elements[1].visual.opacity, 0.25);
    assert_eq!(ui.elements[1].visual.transform.x, 75.);
}

#[test]
fn width_and_height_interpolate_independently_in_hit_space() {
    let mut ui=Ui::parse("<Root><A id='box'/></Root>",
        "A{width:40px;height:20px;transition:width 1s linear,height 2s linear}.large{width:120px;height:100px}").unwrap();
    ui.try_layout(200., 160.).unwrap();
    ui.update(0.);
    assert!(ui.set_class("box", "large"));
    ui.update(1.);
    assert_eq!(ui.inspect_at(49., 15.), Some(0));
    ui.update(1.5);
    assert_eq!(ui.inspect_at(79., 39.), Some(1));
    assert_eq!(ui.inspect_at(81., 39.), Some(0));
    assert_eq!(ui.inspect_at(79., 41.), Some(0));
    ui.update(3.);
    assert_eq!(ui.inspect_at(119., 99.), Some(1));
}
