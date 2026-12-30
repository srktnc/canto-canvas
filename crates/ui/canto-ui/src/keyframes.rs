//! A named animation has one timeline. Each property uses its own surrounding stops.
use crate::motion::{Curve, Mix, Patch, Timing, Visual, list, scalar, time};
use std::rc::Rc;

#[derive(Clone)]
pub(crate) struct Keyframes(Rc<[Stop]>, Properties);

#[derive(Clone, Copy)]
struct Stop {
    at: f32,
    patch: Patch,
    easing: Option<Curve>,
}

#[derive(Clone, Copy, Default)]
struct Properties {
    opacity: bool,
    transform: bool,
    distance: bool,
    bg: bool,
}

/// Clock state shared by interpolation and lifecycle dispatch.
#[derive(Clone, Copy, Debug, PartialEq)]
pub(crate) enum Phase {
    Waiting,
    Active(u64),
    Finished(u64),
}

use crate::css::{declarations, serialize, trim};
use std::{borrow::Borrow, collections::HashMap, hash::Hash};
impl Keyframes {
    #[cfg(test)]
    pub fn parse(body: &str) -> Result<Self, String> {
        Self::from_parts(&crate::css::tokens(body)?)
    }
    pub fn from_parts(body: &[crate::css::Part]) -> Result<Self, String> {
        Self::from_context(body, crate::values::Context::default(), &Default::default())
    }
    pub fn from_context(
        body: &[crate::css::Part],
        ctx: crate::values::Context,
        vars: &crate::values::Vars,
    ) -> Result<Self, String> {
        let mut frames = vec![];
        let mut parts = trim(body);
        while !parts.is_empty() {
            let i = parts
                .iter()
                .position(|part| part.raw == "{")
                .ok_or("expected keyframe block")?;
            let head = serialize(trim(&parts[..i]));
            let mut patch = Patch::default();
            let mut easing = None;
            for prop in declarations(&parts[i].children)? {
                if !prop.important {
                    let value = ctx.value(&prop.value, vars, &prop.name)?;
                    if prop.name == "animation-timing-function" {
                        easing = Some(Curve::parse(&value)?)
                    } else {
                        patch.set(&prop.name, &value)?
                    }
                }
            }
            parts = trim(&parts[i + 1..]);
            for stop in head.split(',').map(str::trim) {
                let at = match stop {
                    "from" => 0.,
                    "to" => 1.,
                    v => scalar(v.strip_suffix('%').ok_or("expected keyframe percentage")?)? / 100.,
                };
                if !(0. ..=1.).contains(&at) {
                    return Err(format!("invalid keyframe {stop}"));
                }
                frames.push(Stop { at, patch, easing });
            }
        }
        if frames.is_empty() {
            return Err("empty keyframes".into());
        }
        frames.sort_by(|a, b| a.at.total_cmp(&b.at));
        // Duplicate offsets cascade in source order. A later rule overrides
        // only the declarations it actually provides.
        frames.dedup_by(|next, prev| {
            if next.at != prev.at {
                return false;
            }
            prev.easing = next.easing.or(prev.easing);
            let p = &mut prev.patch;
            p.opacity = next.patch.opacity.or(p.opacity);
            p.bg = next.patch.bg.or(p.bg);
            p.transform = next.patch.transform.or(p.transform);
            p.distance = next.patch.distance.or(p.distance);
            true
        });
        let mut properties = Properties::default();
        for Stop { patch, .. } in &frames {
            properties.opacity |= patch.opacity.is_some();
            properties.transform |= patch.transform.is_some();
            properties.bg |= patch.bg.is_some();
            properties.distance |= patch.distance.is_some();
        }
        Ok(Self(frames.into(), properties))
    }
    fn sample<T: Mix>(
        &self,
        progress: f32,
        base: T,
        timing: Timing,
        get: impl Fn(&Patch) -> Option<T>,
    ) -> T {
        let mut left = (0., base);
        let mut right = (1., base);
        let mut timing = timing;
        let default_curve = timing.curve;
        for Stop {
            at,
            patch: props,
            easing,
        } in self.0.iter()
        {
            let Some(value) = get(props) else { continue };
            if *at <= progress {
                timing.curve = easing.unwrap_or(default_curve);
                left = (*at, value)
            } else if *at <= right.0 {
                right = (*at, value)
            } else {
                break;
            }
        }
        if left.0 == 1. {
            return left.1;
        }
        let t = (progress - left.0) / (right.0 - left.0);
        left.1.mix(right.1, timing.ease(t))
    }
}

#[derive(Default)]
pub(crate) struct Animations(Vec<Animation>);

impl Animations {
    pub fn local_clocks(&self) -> bool {
        !self.0.is_empty() && self.0.iter().all(|a| a.scroll.is_none())
    }
    // Compare resolved tracks, including the actual keyframe allocation.
    // A name alone cannot distinguish element-dependent CSS variables.
    pub fn same_clock(&self, other: &Self) -> bool {
        self.0.len() == other.0.len()
            && self.0.iter().zip(&other.0).all(|(a, b)| {
                Rc::ptr_eq(&a.frames.0, &b.frames.0)
                    && a.timing == b.timing
                    && a.iterations == b.iterations
                    && a.alternate == b.alternate
                    && a.reverse == b.reverse
                    && a.forwards == b.forwards
                    && a.backwards == b.backwards
                    && a.paused == b.paused
                    && a.additive == b.additive
                    && a.scroll.is_none()
                    && b.scroll.is_none()
            })
    }

    pub fn changes_transform(&self) -> bool {
        self.0.iter().any(|a| a.frames.1.transform)
    }
    pub fn has_projection(&self) -> bool {
        self.0.iter().any(|track| {
            track
                .frames
                .0
                .iter()
                .any(|stop| stop.patch.transform.is_some_and(|t| t.has_projection()))
        })
    }

    pub fn parse<K: Borrow<str> + Hash + Eq>(
        s: &str,
        frames: &HashMap<K, Keyframes>,
    ) -> Result<Self, String> {
        if s == "none" {
            return Ok(Self::default());
        }
        let mut animations = Vec::new();
        for fields in list(s)? {
            let index = fields
                .iter()
                .position(|name| frames.contains_key(*name))
                .ok_or_else(|| format!("unknown animation in {s}"))?;
            let mut options = fields;
            let name = options.remove(index);
            animations.push(Animation::fields(name, &options, frames[name].clone())?);
        }
        Ok(Self(animations))
    }

    /// CSS longhand lists repeat across the named animations.
    pub fn set(&mut self, key: &str, value: &str) -> Result<(), String> {
        if self.0.is_empty() {
            return Err(format!("{key} needs a preceding animation declaration"));
        }
        if matches!(
            key,
            "animation-range" | "animation-range-start" | "animation-range-end"
        ) {
            let ranges = value.split(',').collect::<Vec<_>>();
            for (i, a) in self.0.iter_mut().enumerate() {
                let fields = ranges[i % ranges.len()]
                    .split_whitespace()
                    .collect::<Vec<_>>();
                let percent = |v: &str, default: f32| -> Result<f32, String> {
                    if v == "normal" {
                        return Ok(default);
                    }
                    Ok(scalar(
                        v.strip_suffix('%')
                            .ok_or("expected a percentage for animation range")?,
                    )? / 100.)
                };
                match (key, fields.as_slice()) {
                    ("animation-range", [start, end]) => {
                        a.range = [percent(start, 0.)?, percent(end, 1.)?]
                    }
                    ("animation-range", [start]) => a.range = [percent(start, 0.)?, 1.],
                    ("animation-range-start", [start]) => a.range[0] = percent(start, 0.)?,
                    ("animation-range-end", [end]) => a.range[1] = percent(end, 1.)?,
                    _ => return Err(format!("invalid {key}")),
                }
            }
            return Ok(());
        }
        let fields = list(value)?;
        if fields.iter().any(|item| item.len() != 1) {
            return Err(format!("invalid {key}: {value}"));
        }
        for (i, animation) in self.0.iter_mut().enumerate() {
            animation.set(key, fields[i % fields.len()][0])?;
        }
        Ok(())
    }

    #[cfg(test)]
    pub fn apply(&self, now: f64, v: &mut Visual, running: &mut bool) {
        self.apply_scrolled(now, 0., v, running)
    }

    #[cfg(test)]
    pub fn apply_scrolled(&self, now: f64, progress: f32, v: &mut Visual, running: &mut bool) {
        self.sample(now, [[progress; 3]; 3], false, v, running, |_, _, _| {})
    }

    pub fn names(&self) -> impl ExactSizeIterator<Item = &str> {
        self.0.iter().map(|a| a.name.as_ref())
    }

    pub fn sample(
        &self,
        now: f64,
        progress: [[f32; 3]; 3],
        reduced: bool,
        v: &mut Visual,
        running: &mut bool,
        mut observe: impl FnMut(usize, &Rc<str>, Phase),
    ) {
        for (slot, a) in self.0.iter().enumerate() {
            if reduced {
                if a.iterations.is_some() && a.scroll.is_none() && !a.paused {
                    a.apply(f64::INFINITY, v, &mut false);
                }
                continue;
            }
            let phase = if let Some((source, axis)) = a.scroll {
                let progress = progress[source][axis];
                let loops = a.iterations.unwrap_or(1.);
                let [start, end] = a.range;
                let t = if start == end {
                    if progress < start { 0. } else { 1. }
                } else {
                    ((progress - start) / (end - start)).clamp(0., 1.)
                };
                let elapsed = f64::from(t) * loops * a.timing.seconds;
                a.apply(elapsed, v, &mut false)
            } else {
                a.apply(now, v, running)
            };
            observe(slot, &a.name, phase);
        }
    }
}

struct Animation {
    name: Rc<str>,
    timing: Timing,
    iterations: Option<f64>,
    alternate: bool,
    reverse: bool,
    forwards: bool,
    backwards: bool,
    paused: bool,
    additive: bool,
    scroll: Option<(usize, usize)>,
    range: [f32; 2],
    frames: Keyframes,
}
// Use hardware integer division for ordinary timelines. Keep the full
// nanosecond range for large CSS durations, seeks and reduced-motion infinity.
fn cycle_position(ns: f64, period: f64) -> (u64, bool, f32) {
    if ns < u64::MAX as f64 && period < u64::MAX as f64 {
        let (n, p) = (ns as u64, period as u64);
        let cycles = n / p;
        (cycles, cycles & 1 != 0, (n % p) as f32 / p as f32)
    } else {
        let (n, p) = (ns as u128, period as u128);
        let cycles = n / p;
        (
            cycles.min(u64::MAX.into()) as u64,
            cycles & 1 != 0,
            (n % p) as f32 / p as f32,
        )
    }
}
impl Animation {
    fn fields(name: &str, fields: &[&str], frames: Keyframes) -> Result<Self, String> {
        let mut a = Self {
            name: name.into(),
            timing: Timing::parse("0s", None)?,
            iterations: Some(1.),
            alternate: false,
            reverse: false,
            forwards: false,
            backwards: false,
            paused: false,
            additive: false,
            scroll: None,
            range: [0., 1.],
            frames,
        };
        let mut duration = false;
        let mut delay = false;
        let mut easing = false;
        for &field in fields {
            let key = match field {
                "paused" | "running" => "animation-play-state",
                "forwards" | "backwards" | "both" | "none" => "animation-fill-mode",
                "normal" | "reverse" | "alternate" | "alternate-reverse" => "animation-direction",
                n if n == "infinite" || n.parse::<f64>().is_ok() => "animation-iteration-count",
                t if time(t).is_ok() && !duration => {
                    duration = true;
                    "animation-duration"
                }
                t if time(t).is_ok() && !delay => {
                    delay = true;
                    "animation-delay"
                }
                _ if !easing => {
                    easing = true;
                    "animation-timing-function"
                }
                _ => return Err(format!("unexpected animation option {field}")),
            };
            a.set(key, field)?;
        }
        if !duration {
            return Err("expected animation duration".into());
        }
        Ok(a)
    }
    fn set(&mut self, key: &str, field: &str) -> Result<(), String> {
        match (key, field) {
            ("animation-composition", "replace") => self.additive = false,
            ("animation-composition", "add") => {
                if self.frames.1.bg
                    || self.frames.1.distance
                    || self
                        .frames
                        .0
                        .iter()
                        .any(|stop| stop.patch.transform.is_some_and(|t| t.has_projection()))
                {
                    return Err("additive tracks support opacity and affine transforms".into());
                }
                self.additive = true;
            }
            ("animation-delay", _) => self.timing.delay = time(field)?,
            ("animation-duration", _) => {
                self.timing.seconds = time(field)?;
                if self.timing.seconds <= 0. {
                    return Err("animation needs a positive duration".into());
                }
            }
            ("animation-play-state", "running" | "paused") => self.paused = field == "paused",
            ("animation-direction", "normal" | "reverse" | "alternate" | "alternate-reverse") => {
                self.alternate = field.starts_with("alternate");
                self.reverse = field.ends_with("reverse")
            }
            ("animation-fill-mode", "none" | "forwards" | "backwards" | "both") => {
                self.forwards = matches!(field, "both" | "forwards");
                self.backwards = matches!(field, "both" | "backwards")
            }
            ("animation-iteration-count", "infinite") => self.iterations = None,
            ("animation-iteration-count", _) => {
                self.iterations = Some(
                    field
                        .parse::<f64>()
                        .ok()
                        .filter(|&i| i > 0. && i <= u32::MAX as f64)
                        .ok_or("invalid iteration count")?,
                )
            }
            ("animation-timing-function", _) => self.timing.curve = Curve::parse(field)?,
            ("animation-timeline", "auto") => self.scroll = None,
            ("animation-timeline", value) => {
                let args = value
                    .strip_prefix("scroll(")
                    .and_then(|v| v.strip_suffix(')'))
                    .ok_or("expected scroll()")?;
                let (mut source, mut axis) = (None, None);
                for word in args.split_whitespace() {
                    match word {
                        "nearest" | "self" | "root" if source.is_none() => {
                            source = Some(match word {
                                "self" => 1,
                                "root" => 2,
                                _ => 0,
                            })
                        }
                        "x" | "inline" if axis.is_none() => axis = Some(1),
                        "y" | "block" if axis.is_none() => axis = Some(2),
                        _ => return Err(format!("invalid scroll timeline: {value}")),
                    }
                }
                self.scroll = Some((source.unwrap_or(0), axis.unwrap_or(0)));
            }
            _ => return Err(format!("invalid {key}: {field}")),
        }
        Ok(())
    }
    pub fn apply(&self, now: f64, v: &mut Visual, running: &mut bool) -> Phase {
        let elapsed = if self.paused { 0. } else { now };
        let elapsed = elapsed - self.timing.delay;
        let ns = (elapsed * 1e9).round();
        let period = (self.timing.seconds * 1e9).round();
        let (iteration, mut progress, phase) = match self.iterations {
            _ if elapsed < 0. => {
                *running |= !self.paused;
                if !self.backwards {
                    return Phase::Waiting;
                }
                (0, 0., Phase::Waiting)
            }
            Some(count) if ns as u128 >= (count * (period as u128) as f64).round() as u128 => {
                let last = (count.ceil() as u32) - 1;
                let phase = Phase::Finished(last.into());
                if !self.forwards && self.scroll.is_none() {
                    return phase;
                }
                (last, (count - f64::from(last)) as f32, phase)
            }
            _ => {
                *running |= !self.paused;
                let (cycles, odd, fraction) = cycle_position(ns, period);
                (u32::from(odd), fraction, Phase::Active(cycles))
            }
        };
        if self.reverse ^ (self.alternate && iteration % 2 == 1) {
            progress = 1. - progress
        }
        // A compositor-only animation should never scan unrelated property stops.
        let properties = self.frames.1;
        if properties.opacity {
            let (base, underlying) = if self.additive {
                (0., v.opacity)
            } else {
                (v.opacity, 0.)
            };
            v.opacity = (underlying
                + self
                    .frames
                    .sample(progress, base, self.timing, |p| p.opacity))
            .clamp(0., 1.);
        }
        if properties.transform {
            let base = if self.additive {
                Default::default()
            } else {
                v.transform
            };
            let effect = self
                .frames
                .sample(progress, base, self.timing, |p| p.transform);
            v.transform = if self.additive {
                v.transform.append(effect)
            } else {
                effect
            };
        }
        if properties.distance {
            v.distance = self
                .frames
                .sample(progress, v.distance, self.timing, |p| p.distance);
        }
        if properties.bg {
            v.bg = self.frames.sample(progress, v.bg, self.timing, |p| p.bg);
        }
        phase
    }
}

impl Animations {
    /// GPU ABI matches css-motion.wgsl. Each node has one immutable record.
    pub(crate) fn gpu_record(
        &self,
        base: Visual,
        r: crate::paint::Rect,
        radius: f32,
    ) -> Result<[[f32; 4]; 11], String> {
        let (x, y) = base.origin.point(r);
        let mut stops = [base; 2];
        let mut timing = [0., 1., 0., 0.];
        let mut curve = [0.; 4];
        if !self.0.is_empty() {
            let [a] = self.0.as_slice() else {
                return Err("one GPU animation per box".into());
            };
            if a.additive {
                return Err("additive tracks need UI sampling".into());
            }
            if a.scroll.is_some() || a.frames.1.distance {
                return Err("scroll and path motion need UI sampling".into());
            }
            // The endpoint shader has one curve. A local easing is valid
            // only when every animated property has that outgoing segment.
            let mut easing = a.timing.curve;
            if let Some(Stop {
                at: 0.,
                patch,
                easing: Some(local),
            }) = a.frames.0.first()
            {
                let props = a.frames.1;
                if (props.bg && patch.bg.is_none())
                    || (props.opacity && patch.opacity.is_none())
                    || (props.transform && patch.transform.is_none())
                {
                    return Err("different property curves need UI sampling".into());
                }
                easing = *local;
            }
            curve = match easing {
                Curve::Linear => [0.; 4],
                Curve::Bezier(v) => v,
                Curve::Steps { n, first, jumps } => [n as f32, f32::from(first), jumps as f32, 0.],
                Curve::Spring { .. } => return Err("spring easing needs UI sampling".into()),
            };
            let flags = u8::from(a.alternate)
                | u8::from(a.reverse) << 1
                | u8::from(a.forwards) << 2
                | u8::from(a.backwards) << 3
                | u8::from(a.paused) << 4
                | u8::from(matches!(easing, Curve::Steps { .. })) << 5;
            timing = [
                a.timing.delay as f32,
                a.timing.seconds as f32,
                a.iterations.unwrap_or(-1.) as f32,
                flags as f32,
            ];
            for Stop { at, patch, .. } in a.frames.0.iter() {
                if *at != 0. && *at != 1. {
                    return Err("intermediate stops need UI sampling".into());
                }
                patch.apply(&mut stops[*at as usize]);
            }
        }
        let rgba = |v: Visual| {
            let c = v.bg;
            [c.r * c.a, c.g * c.a, c.b * c.a, c.a]
        };
        let [start, end] = stops;
        let record = [
            [r.x, r.y, r.w, r.h],
            [x, y, radius, base.opacity],
            timing,
            curve,
            base.transform.gpu_pose(r)?,
            start.transform.gpu_pose(r)?,
            end.transform.gpu_pose(r)?,
            rgba(base),
            rgba(start),
            rgba(end),
            [start.opacity, end.opacity, 0., 0.],
        ];
        if !record.iter().flatten().all(|n| n.is_finite()) || timing[1] <= 0. {
            return Err("invalid GPU animation".into());
        }
        Ok(record)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn cycle_position_matches_wide_division_at_clock_boundaries() {
        for ns in [
            0.,
            1.,
            999999999.,
            1e9,
            1e9 + 1.,
            u64::MAX as f64 - 2048.,
            u64::MAX as f64,
            1e24,
            f64::INFINITY,
        ] {
            for period in [1., 3., 1e9, 1e10, u64::MAX as f64, 1e27] {
                let n = ns as u128;
                let p = period as u128;
                let cycles = n / p;
                assert_eq!(
                    cycle_position(ns, period),
                    (
                        cycles.min(u64::MAX as u128) as u64,
                        cycles % 2 == 1,
                        (n % p) as f32 / p as f32
                    )
                );
            }
        }
    }

    #[test]
    fn reject_orphan_longhands_and_malformed_easing() {
        assert!(
            Animations::default()
                .set("animation-delay", "200ms")
                .is_err()
        );
        let frames = HashMap::from([(
            "fade",
            Keyframes::parse("from{opacity:0}to{opacity:1}").unwrap(),
        )]);
        let mut a = Animations::parse("fade 1s", &frames).unwrap();
        assert!(
            a.set("animation-timing-function", "steps(2, bogus)")
                .is_err()
        );
        assert!(a.set("animation-direction", "clockwise").is_err());
        assert!(a.set("animation-unknown", "any").is_err());
    }

    #[test]
    fn fractional_iterations_hold_the_partial_final_cycle() {
        let frames = HashMap::from([(
            "fade",
            Keyframes::parse("from{opacity:0}to{opacity:1}").unwrap(),
        )]);
        let mut track =
            Animations::parse("fade 1s linear 1.25 alternate forwards", &frames).unwrap();
        let mut v = Visual::default();
        let mut running = false;
        track.apply(1.25, &mut v, &mut running);
        assert_eq!(v.opacity, 0.75);
        assert!(!running);
        track.set("animation-iteration-count", ".25").unwrap();
        track.set("animation-timeline", "scroll()").unwrap();
        track.apply_scrolled(0., 0.5, &mut v, &mut running);
        assert_eq!(v.opacity, 0.125);
        track.apply_scrolled(0., 1., &mut v, &mut running);
        assert_eq!(v.opacity, 0.25);
        assert!(!running);
    }
    #[test]
    fn combine_animations_and_pause_one() {
        let frames = HashMap::from([
            (
                "fade",
                Keyframes::parse("from{opacity:0}to{opacity:1}").unwrap(),
            ),
            (
                "slide",
                Keyframes::parse("from{transform:translateX(0)}to{transform:translateX(80px)}")
                    .unwrap(),
            ),
        ]);
        let mut a = Animations::parse(
            "fade 1s linear -250ms paused, 2s steps(4,end) slide 500ms reverse both",
            &frames,
        )
        .unwrap();
        let mut v = Visual::default();
        let mut running = false;
        a.apply(0., &mut v, &mut running);
        assert_eq!(v.opacity, 0.25);
        assert_eq!(v.transform.x, 80.);
        assert!(running);
        a.apply(1.6, &mut v, &mut true);
        assert_eq!(v.transform.x, 20.);
        running = false;
        a.apply(3., &mut v, &mut running);
        assert_eq!(v.transform.x, 0.);
        assert!(!running);
        a.set("animation-timeline", "auto,scroll()").unwrap();
        a.set("animation-delay", "-250ms,0s").unwrap();
        a.apply_scrolled(3., 0.25, &mut v, &mut running);
        assert_eq!(v.transform.x, 60.);
        assert!(!running);
    }
}

#[test]
fn easing_is_per_property_segment_and_cascades_at_equal_offsets() {
    let frames=HashMap::from([("pulse",Keyframes::parse("from{opacity:0; animation-timing-function:steps(2,end)} 50%{opacity:0.4} 50%{opacity:0.5;animation-timing-function:step-start}to{opacity:1}").unwrap())]);
    let track = Animations::parse("pulse 1s linear forwards", &frames).unwrap();
    for (t, expected) in [(0.1, 0.), (0.3, 0.25), (0.6, 1.), (1., 1.)] {
        let mut visual = Visual::default();
        track.apply(t, &mut visual, &mut false);
        assert_eq!(visual.opacity, expected);
    }
    assert!(Keyframes::parse("from{animation-timing-function:bad}").is_err());
}
