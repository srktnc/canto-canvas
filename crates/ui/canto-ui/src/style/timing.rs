use super::*;
use crate::motion::{Curve, Timing, list, time};

fn items(value: &str) -> Result<Vec<&str>, String> {
    list(value)?
        .into_iter()
        .map(|v| {
            if v.len() == 1 {
                Ok(v[0])
            } else {
                Err(format!("expected comma-separated values in {value}"))
            }
        })
        .collect()
}

impl Style {
    pub(super) fn finish_motion(
        &mut self,
        frames: &HashMap<String, Keyframes>,
    ) -> Result<(), String> {
        let value = |k: &str| self.computed.get(k).map(String::as_str);
        if let Some(names) = value("animation-name") {
            if names == "none" {
                self.animation = Animations::default()
            } else {
                let durations = items(
                    value("animation-duration").ok_or("animation-name needs animation-duration")?,
                )?;
                let tracks = items(names)?
                    .into_iter()
                    .enumerate()
                    .map(|(i, name)| format!("{} {}", name, durations[i % durations.len()]))
                    .collect::<Vec<_>>()
                    .join(",");
                self.animation = Animations::parse(&tracks, frames)?;
            }
        }
        if let Some(range) = value("animation-range") {
            self.animation.set("animation-range", range)?
        }
        for (k, v) in &self.computed {
            if k.starts_with("animation-")
                && !matches!(k.as_str(), "animation-name" | "animation-range")
            {
                self.animation.set(k, v)?
            }
        }
        if self.computed.keys().any(|k| k.starts_with("transition-")) {
            let mut entries = Vec::new();
            if let Some(s) = value("transition").filter(|s| *s != "none") {
                for t in list(s)? {
                    entries.push((t[0], Timing::fields(&t[1..])?))
                }
            }
            if let Some(names) = value("transition-property") {
                let old = std::mem::take(&mut entries);
                if names != "none" {
                    for (i, name) in items(names)?.into_iter().enumerate() {
                        let base = if old.is_empty() {
                            Timing::parse("0s", None)?
                        } else {
                            old[i % old.len()].1
                        };
                        entries.push((name, base));
                    }
                }
            } else if entries.is_empty() && !self.computed.contains_key("transition") {
                entries.push(("all", Timing::parse("0s", None)?))
            }
            for (k, v) in self.computed.iter().filter(|(k, _)| {
                k.starts_with("transition-") && k.as_str() != "transition-property"
            }) {
                let fields = items(v)?;
                for (i, (_, timing)) in entries.iter_mut().enumerate() {
                    let field = fields[i % fields.len()];
                    match k.as_str() {
                        "transition-delay" => timing.delay = time(field)?,
                        "transition-duration" => {
                            timing.seconds = Timing::parse(field, None)?.seconds
                        }
                        "transition-timing-function" => timing.curve = Curve::parse(field)?,
                        _ => return Err(format!("unknown transition property {k}")),
                    }
                }
            }
            self.transitions = Transitions::default();
            for (name, timing) in entries {
                self.transitions.set(name, timing)?
            }
        }
        if ["translate", "rotate", "scale"]
            .iter()
            .any(|k| value(k).is_some())
        {
            let mut combined = String::new();
            for key in ["translate", "rotate", "scale"] {
                if let Some(v) = value(key).filter(|v| *v != "none") {
                    let args = v.split_whitespace().collect::<Vec<_>>().join(",");
                    combined.push_str(&format!("{key}({args}) "));
                }
            }
            if let Some(transform) = value("transform").filter(|v| *v != "none") {
                combined.push_str(transform)
            }
            self.base.transform = if combined.is_empty() {
                Transform::default()
            } else {
                Transform::parse(combined.trim())?
            }
        }
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn keyframe_environment_and_scroll_ranges() {
        let sheet=Sheet::parse("
        @keyframes move {from{transform:translateX(0);background:currentColor}
                         to{transform:translateX(calc(var(--x) + 1em));background:blue}}
        Box{--x:10px;color:red;font-size:20px;animation:move 1s linear;animation-timeline:scroll();animation-range:20% 80%}").unwrap();
        let s = sheet.resolve(&[0], None, Context::default()).unwrap();
        for (p, x) in [(0., 0.), (0.5, 15.), (0.8, 30.)] {
            let mut v = s.base;
            let mut running = false;
            s.animation.apply_scrolled(1., p, &mut v, &mut running);
            assert!((v.transform.x - x).abs() < 0.001);
            assert!(!running);
            if p == 0. {
                assert_eq!(v.bg, Color::rgb(255, 0, 0));
            }
        }
    }
    #[test]
    fn motion_longhands_apply_lists_and_delays() {
        let sheet=Sheet::parse("Box {translate: 10px 20px; rotate:1turn;scale:0.8;transition-duration:1s, 500ms;transition-property:transform,opacity;transition-timing-function:linear;transition-delay:-250ms}").unwrap();
        let s = sheet.resolve(&[0], None, Context::default()).unwrap();
        assert_eq!(s.base.transform.x, 10.);
        let mut motion = crate::motion::Motion::new(Visual::default());
        let mut to = s.base;
        to.opacity = 0.;
        let result = motion.update(to, &s.transitions, 0., &mut false);
        assert_eq!(result.transform.x, 2.5);
        assert_eq!(result.opacity, 0.5);
    }
}
