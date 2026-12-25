//! Import two-dimensional transform channels from one named Lottie layer.
use super::Timeline;
use serde_json::Value;

/// A local layer pose. Positions use source units, rotation is in radians.
#[derive(Clone, Copy, Debug)]
pub struct Pose {
    pub position: [f32; 2],
    pub anchor: [f32; 2],
    pub scale: [f32; 2],
    pub rotation: f32,
    pub opacity: f32,
}
pub struct LottieTransform {
    position: [Timeline; 2],
    anchor: [Timeline; 2],
    scale: [Timeline; 2],
    rotation: Timeline,
    opacity: Timeline,
}

fn number(v: &Value) -> Result<f32, String> {
    v.as_f64()
        .map(|v| v as f32)
        .filter(|v| v.is_finite())
        .ok_or_else(|| "expected a finite Lottie number".into())
}
fn component(v: &Value, index: usize) -> Result<f32, String> {
    if v.is_array() {
        number(&v[index])
    } else if index == 0 {
        number(v)
    } else {
        Err("missing vector component".into())
    }
}
impl LottieTransform {
    /// Supports constant and keyframed p/a/s/r/o, including hold keys and
    /// temporal Bézier handles. Does not import layer artwork or parenting.
    pub fn parse(json: &str, layer: &str) -> Result<Self, String> {
        let file: Value = serde_json::from_str(json).map_err(|e| e.to_string())?;
        let rate = number(&file["fr"])?;
        if rate <= 0. {
            return Err("invalid frame rate".into());
        }
        let start = file.get("ip").map(number).transpose()?.unwrap_or(0.);
        let source = file["layers"]
            .as_array()
            .and_then(|ls| ls.iter().find(|l| l["nm"] == layer))
            .ok_or("unknown Lottie layer")?;
        if source["ddd"] == 1 || source.get("parent").is_some() {
            return Err("expected an unparented 2D layer".into());
        }
        let ks = source["ks"].as_object().ok_or("missing transform data")?;
        let track = |key: &str, index: usize, fallback: f32| -> Result<Timeline, String> {
            let mut timeline = Timeline::default();
            let Some(channel) = ks.get(key) else {
                timeline.key(0., fallback, "linear")?;
                return Ok(timeline);
            };
            let k = &channel["k"];
            if channel["a"] == 1 {
                let keys = k
                    .as_array()
                    .filter(|v| !v.is_empty())
                    .ok_or("missing keyframes")?;
                for (i, frame) in keys.iter().enumerate() {
                    if frame.get("to").is_some() || frame.get("ti").is_some() {
                        return Err("spatial splines unsupported".into());
                    }
                    let time = (number(&frame["t"])? - start) / rate;
                    let value = frame
                        .get("s")
                        .or_else(|| i.checked_sub(1).and_then(|j| keys[j].get("e")))
                        .ok_or("missing Lottie key value")?;
                    let curve = if frame["h"] == 1 {
                        "steps(1, end)".to_owned()
                    } else if frame["o"].is_object() && frame["i"].is_object() {
                        let handle = |v: &Value| component(v, index).or_else(|_| component(v, 0));
                        format!(
                            "cubic-bezier({}, {}, {}, {})",
                            handle(&frame["o"]["x"])?,
                            handle(&frame["o"]["y"])?,
                            handle(&frame["i"]["x"])?,
                            handle(&frame["i"]["y"])?
                        )
                    } else {
                        "linear".into()
                    };
                    timeline.key(time, component(value, index)?, &curve)?;
                }
            } else {
                timeline.key(0., component(k, index)?, "linear")?
            }
            Ok(timeline)
        };
        Ok(Self {
            position: [track("p", 0, 0.)?, track("p", 1, 0.)?],
            anchor: [track("a", 0, 0.)?, track("a", 1, 0.)?],
            scale: [track("s", 0, 100.)?, track("s", 1, 100.)?],
            rotation: track("r", 0, 0.)?,
            opacity: track("o", 0, 100.)?,
        })
    }
    pub fn sample(&self, seconds: f32) -> Pose {
        Pose {
            position: self.position.each_ref().map(|v| v.sample(seconds)),
            anchor: self.anchor.each_ref().map(|v| v.sample(seconds)),
            scale: self.scale.each_ref().map(|v| v.sample(seconds) * 0.01),
            rotation: self.rotation.sample(seconds).to_radians(),
            opacity: (self.opacity.sample(seconds) * 0.01).clamp(0., 1.),
        }
    }
}
#[test]
fn import_linear_and_held_tracks() {
    let src = r#"{"fr":30,"layers":[{"nm":"Test","ks":{"p":{"a":1,"k":[{"t":0,"s":[20,0]},{"t":30,"s":[100,50]}]},"s":{"a":0,"k":[50,90]},"o":{"a":1,"k":[{"t":0,"s":[10],"h":1},{"t":30,"s":[100]}]}}}]}"#;
    let t = LottieTransform::parse(src, "Test").unwrap();
    let pose = t.sample(0.5);
    assert_eq!(pose.position, [60., 25.]);
    assert_eq!(pose.scale[0], 0.5);
    assert!((pose.opacity - 0.1).abs() < 0.0001);
    assert_eq!(t.sample(1.).opacity, 1.);
    assert!(LottieTransform::parse(src, "missing").is_err())
}
