//! A named animation has one timeline. Each property uses its own surrounding stops.
use crate::motion::{Mix, Patch, Timing, Visual, scalar};
use std::rc::Rc;

#[derive(Clone)]
pub(crate) struct Keyframes(Rc<[(f32, Patch)]>);

/// Split one CSS block, including the nested blocks inside @keyframes.
pub(crate) fn block(css: &str) -> Result<(&str, &str, &str), String> {
    let (head, tail) = css.split_once('{').ok_or("expected {")?;
    let mut depth = 1;
    for (i, c) in tail.char_indices() {
        match c {
            '{' => depth += 1,
            '}' => depth -= 1,
            _ => continue,
        }
        if depth == 0 {
            return Ok((head.trim(), &tail[..i], &tail[i + 1..]));
        }
    }
    Err("expected }".into())
}

pub(crate) fn declarations(body: &str) -> Result<Vec<(&str, &str)>, String> {
    body.split(';')
        .map(str::trim)
        .filter(|s| !s.is_empty())
        .map(|entry| {
            let (k, v) = entry
                .split_once(':')
                .ok_or_else(|| format!("bad declaration {entry}"))?;
            Ok((k.trim(), v.trim()))
        })
        .collect()
}

impl Keyframes {
    pub fn parse(mut body: &str) -> Result<Self, String> {
        let mut frames = vec![];
        while !body.trim().is_empty() {
            let (head, props, rest) = block(body)?;
            let mut patch = Patch::default();
            for (key, value) in declarations(props)? {
                patch.set(key, value)?;
            }
            for stop in head.split(',').map(str::trim) {
                let at = match stop {
                    "from" => 0.,
                    "to" => 1.,
                    v => scalar(v.strip_suffix('%').ok_or("expected keyframe percentage")?)? / 100.,
                };
                if !(0. ..=1.).contains(&at) {
                    return Err(format!("invalid keyframe {stop}"));
                }
                frames.push((at, patch));
            }
            body = rest;
        }
        if frames.is_empty() {
            return Err("empty keyframes".into());
        }
        frames.sort_by(|a, b| a.0.total_cmp(&b.0));
        Ok(Self(frames.into()))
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
        for (at, props) in self.0.iter() {
            let Some(value) = get(props) else { continue };
            if *at <= progress {
                left = (*at, value)
            } else if *at <= right.0 {
                right = (*at, value)
            } else {
                break;
            }
        }
        if progress == left.0 {
            return left.1;
        }
        let t = (progress - left.0) / (right.0 - left.0);
        left.1.mix(right.1, timing.ease(t))
    }
}

pub(crate) struct Animation {
    timing: Timing,
    iterations: Option<u32>,
    alternate: bool,
    forwards: bool,
    frames: Keyframes,
}
impl Animation {
    pub fn parse(s: &str, frames: Keyframes) -> Result<Self, String> {
        let mut fields = s.split_whitespace().skip(1);
        let duration = fields.next().ok_or("missing animation duration")?;
        let (mut easing, mut iterations, mut alternate, mut forwards) =
            (None, Some(1), false, false);
        for option in fields {
            match option {
                "infinite" => iterations = None,
                "alternate" => alternate = true,
                "forwards" => forwards = true,
                n if n.bytes().all(|b| b.is_ascii_digit()) => {
                    iterations = Some(
                        n.parse::<u32>()
                            .ok()
                            .filter(|i| *i != 0)
                            .ok_or("invalid iteration count")?,
                    )
                }
                name if easing.is_none() => easing = Some(name),
                _ => return Err(format!("unexpected animation option {option}")),
            }
        }
        let timing = Timing::parse(duration, easing)?;
        if timing.seconds == 0. {
            return Err("animation needs a positive duration".into());
        }
        Ok(Self {
            timing,
            iterations,
            alternate,
            forwards,
            frames,
        })
    }

    pub fn apply(&self, now: f64, v: &mut Visual, running: &mut bool) {
        // Use integer clock ticks so e.g. 600ms lands exactly on the third
        // boundary of a 200ms animation, including after a restart.
        let ns = (now * 1e9).round() as u128;
        let period = (self.timing.seconds * 1e9).round() as u128;
        let cycles = ns / period;
        let (iteration, mut progress) = match self.iterations {
            Some(count) if cycles >= u128::from(count) => {
                if !self.forwards {
                    return;
                }
                (count - 1, 1.)
            }
            _ => {
                *running = true;
                ((cycles % 2) as u32, (ns % period) as f32 / period as f32)
            }
        };
        if self.alternate && iteration % 2 == 1 {
            progress = 1. - progress;
        }
        v.opacity = self
            .frames
            .sample(progress, v.opacity, self.timing, |p| p.opacity);
        v.transform = self
            .frames
            .sample(progress, v.transform, self.timing, |p| p.transform);
        v.bg = self.frames.sample(progress, v.bg, self.timing, |p| p.bg);
    }
}
