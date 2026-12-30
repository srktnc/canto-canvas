//! Visual controls are restricted to CSS forms that we can edit losslessly.
//! Other valid CSS stays intact until an explicit replacement.
use super::*;

pub const TRIANGLE: &str = "polygon(50% 0%, 100% 100%, 0% 100%)";
pub const DIAMOND: &str = "polygon(50% 0%, 100% 50%, 50% 100%, 0% 50%)";

#[derive(Clone)]
pub struct Gradient {
    pub angle: f32,
    pub stops: Vec<String>,
}
impl Gradient {
    pub fn parse(css: &str) -> Option<Self> {
        let mut parts = css
            .strip_prefix("linear-gradient(")?
            .strip_suffix(')')?
            .split(',')
            .map(str::trim);
        let angle = parts.next()?.strip_suffix("deg")?.parse::<f32>().ok()?;
        let stops: Vec<_> = parts.map(str::to_string).collect();
        if !(2..=6).contains(&stops.len()) || !angle.is_finite() {
            return None;
        }
        for stop in &stops {
            let mut fields = stop.split_whitespace();
            let hex = fields.next()?.strip_prefix('#')?;
            if !matches!(hex.len(), 6 | 8) || !hex.bytes().all(|b| b.is_ascii_hexdigit()) {
                return None;
            }
            if let Some(at) = fields.next() {
                at.strip_suffix('%')?.parse::<f32>().ok()?;
            }
            if fields.next().is_some() {
                return None;
            }
        }
        Some(Self { angle, stops })
    }
    pub fn css(&self) -> String {
        format!(
            "linear-gradient({}deg, {})",
            self.angle,
            self.stops.join(", ")
        )
    }
    pub fn edit_count(&mut self, index: usize, add: bool) -> usize {
        let index = index.min(self.stops.len() - 1);
        if add && self.stops.len() < 6 {
            let slot = index.min(self.stops.len() - 2) + 1;
            let ink = self.stops[index]
                .split_whitespace()
                .next()
                .unwrap()
                .to_owned();
            self.stops.insert(slot, ink);
            return slot;
        }
        if !add && self.stops.len() > 2 {
            self.stops.remove(index);
        }
        index.min(self.stops.len() - 1)
    }
    pub fn recolor(&mut self, index: usize, color: &str) {
        let stop = &mut self.stops[index];
        stop.replace_range(
            ..stop.find(char::is_whitespace).unwrap_or(stop.len()),
            color,
        );
    }
}
pub fn polygon(layer: &Layer) -> Option<Vec<[f32; 2]>> {
    let list = layer
        .clip
        .as_deref()?
        .strip_prefix("polygon(")?
        .strip_suffix(')')?;
    let mut nodes = vec![];
    for pair in list.split(',') {
        let mut xy = pair.split_whitespace();
        let number = |v: &str| {
            if v == "0" {
                Some(0.)
            } else {
                v.strip_suffix('%')?
                    .parse::<f32>()
                    .ok()
                    .filter(|n| n.is_finite())
            }
        };
        nodes.push([number(xy.next()?)?, number(xy.next()?)?]);
        if xy.next().is_some() {
            return None;
        }
    }
    (3..=128).contains(&nodes.len()).then_some(nodes)
}
pub fn clip(points: &[[f32; 2]]) -> String {
    let pairs: Vec<_> = points.iter().map(|[x, y]| format!("{x}% {y}%")).collect();
    format!("polygon({})", pairs.join(", "))
}

pub fn shadow(layer: &Layer) -> Option<([f32; 3], &str)> {
    let mut fields = layer.shadow.as_deref()?.split_whitespace();
    let mut dims = [0.; 3];
    for n in &mut dims {
        let v = fields.next()?;
        if v != "0" {
            *n = v
                .strip_suffix("px")?
                .parse::<f32>()
                .ok()
                .filter(|n| n.is_finite())?;
        }
    }
    let color = fields.next()?;
    (fields.next().is_none() && color.starts_with('#') && !color.contains(','))
        .then_some((dims, color))
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn editable_polygon_gradient_easing_and_artboards_survive_source_and_json() {
        let mut p = Project::default();
        p.boards.push([320, 630]);
        let sun = &mut p.layers[0];
        sun.easing = Some([0.42, 0., 1., 1.]);
        sun.shadow = Some("0 4px 12px #17152f55".into());
        assert_eq!(shadow(sun), Some(([0., 4., 12.], "#17152f55")));
        sun.pixels = [true, false, false, true];
        sun.clip = Some(TRIANGLE.into());
        let mut nodes = polygon(sun).unwrap();
        nodes[0] = [37.2, 2.];
        sun.clip = Some(clip(&nodes));
        let mut gradient =
            Gradient::parse("linear-gradient(160deg, #123456, #111111 70%)").unwrap();
        gradient.recolor(1, COLORS[2]);
        sun.color = gradient.css();
        assert!(sun.color.ends_with("#f47470 70%)"));
        assert!(sun.bounds(75).y > 52.);
        let (xml, css) = p.source();
        canto_canvas::compiler::compile(&xml, &css).unwrap();
        let restored = Project::from_sources(&xml, &css).unwrap();
        let decoded: Project =
            serde_json::from_slice(&serde_json::to_vec(&restored).unwrap()).unwrap();
        assert_eq!(decoded.source(), (xml, css));
        assert_eq!(polygon(&decoded.layers[0]), Some(nodes));
        assert_eq!(decoded.boards, p.boards);
        let mut view = decoded.view().unwrap();
        view.try_layout(320., 630.).unwrap();
        let rect = view.get("layer0").unwrap().bounds;
        assert_eq!((rect.x, rect.w, rect.h), (376., 84., 168.));
    }
}

#[test]
fn gradient_edits_preserve_existing_stop_offsets() {
    let mut g = Gradient::parse("linear-gradient(45deg, #112233 10%, #8899aa 90%)").unwrap();
    assert_eq!(g.edit_count(1, true), 1);
    assert_eq!(g.stops[2], "#8899aa 90%");
    g.recolor(1, "#445566");
    for _ in 0..8 {
        g.edit_count(0, true);
    }
    assert_eq!(g.stops.len(), 6);
    for _ in 0..8 {
        g.edit_count(1, false);
    }
    assert_eq!(g.stops.len(), 2);
    assert_eq!(g.css(), "linear-gradient(45deg, #112233 10%, #8899aa 90%)");
}
