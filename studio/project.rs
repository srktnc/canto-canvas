//! The editor and exporter share a single layout description. The preview
//! actually parses the emitted XML and CSS, including all animation stops.
use canto_canvas::{paint::Rect, ui::Ui};
use serde::{Deserialize, Serialize};
use std::{collections::BTreeMap, fmt::Write, fs, path::Path};

pub const WIDTH: f32 = 640.;
pub const HEIGHT: f32 = 420.;
pub const COLORS: [&str; 6] = [
    "#fff5d8", "#ffb66b", "#f47470", "#ac99ff", "#66dac7", "#17152f",
];
pub const END: u16 = 300;
#[derive(Clone, Serialize, Deserialize)]
pub struct Layer {
    pub name: String,
    #[serde(default)]
    pub id: Option<String>,
    #[serde(default)]
    pub pixels: [bool; 4],
    #[serde(default)]
    pub serif: Option<bool>,
    #[serde(default = "default_weight")]
    pub weight: f32,
    pub text: Option<String>,
    pub asset: Option<usize>,
    pub x: f32,
    pub y: f32,
    pub w: f32,
    pub h: f32,
    pub radius: f32,
    pub size: f32,
    pub color: String,
    pub opacity: f32,
    pub clip: Option<String>,
    pub hidden: bool,
    pub keys: BTreeMap<u16, (f32, f32)>,
}
impl Layer {
    pub fn new(name: &str, xy: [f32; 4], color: &str) -> Self {
        let [x, y, w, h] = xy;
        Self {
            name: name.into(),
            id: None,
            pixels: [false; 4],
            serif: None,
            weight: default_weight(),
            text: None,
            asset: None,
            x,
            y,
            w,
            h,
            radius: 0.,
            size: 24.,
            color: color.into(),
            opacity: 1.,
            clip: None,
            hidden: false,
            keys: Default::default(),
        }
    }
    pub fn label(name: &str, xy: [f32; 4], size: f32, text: &str) -> Self {
        let mut l = Self::new(name, xy, COLORS[0]);
        l.text = Some(text.into());
        l.size = size;
        l
    }
    pub fn bounds(&self, t: u16) -> Rect {
        let (mut x, mut y) = (self.x, self.y);
        if !self.keys.is_empty() {
            let (t1, p) = self
                .keys
                .range(..=t)
                .next_back()
                .map(|(a, b)| (*a, *b))
                .unwrap_or((0, (x, y)));
            let (t2, q) = self
                .keys
                .range(t..)
                .next()
                .map(|(a, b)| (*a, *b))
                .unwrap_or((END, (x, y)));
            let f = if t2 > t1 {
                (t - t1) as f32 / (t2 - t1) as f32
            } else {
                0.
            };
            x = p.0 * (1. - f) + q.0 * f;
            y = p.1 * (1. - f) + q.1 * f;
        }
        Rect::new(x, y, self.w, self.h)
    }
    pub fn position(&mut self, t: u16, x: f32, y: f32) {
        if self.keys.is_empty() {
            self.x = x;
            self.y = y;
        } else {
            self.keys.insert(t, (x, y));
        }
    }
}
#[derive(Clone, Serialize, Deserialize)]
pub struct Project {
    pub layers: Vec<Layer>,
    #[serde(default = "default_background")]
    pub background: String,
}
fn default_weight() -> f32 {
    520.
}
fn default_background() -> String {
    "linear-gradient(160deg, #5b447f, #ef7878 34%, #ffbd76 55%, #e9847d)".into()
}
impl Default for Project {
    fn default() -> Self {
        let mut sun = Layer::new(
            "Sun",
            [376., 67., 168., 168.],
            "linear-gradient(180deg, #fff9c3, #ffbd68)",
        );
        sun.radius = 84.;
        sun.keys = BTreeMap::from([(0, (376., 67.)), (150, (376., 25.)), (300, (376., 67.))]);
        let mut ridge = Layer::new(
            "Far peaks",
            [0., 117., 640., 303.],
            "linear-gradient(165deg, #cc6685, #673768 70%)",
        );
        ridge.clip=Some("polygon(0 55%, 12% 32%, 25% 50%, 47% 14%, 60% 37%, 69% 24%, 77% 35%, 95% 3%, 100% 8%, 100% 100%, 0 100%)".into());
        let mut hills = Layer::new(
            "Mountain",
            [0., 175., 640., 245.],
            "linear-gradient(160deg, #74365f, #301e46 70%)",
        );
        hills.clip = Some(
            "polygon(0 8%, 18% 34%, 35% 20%, 57% 47%, 76% 19%, 100% 35%, 100% 100%,0 100%)".into(),
        );
        let mut front = Layer::new(
            "Valley",
            [0., 238., 640., 182.],
            "linear-gradient(145deg, #33234b, #171a38)",
        );
        front.clip =
            Some("polygon(0 10%, 29% 32%, 51% 18%, 70% 33%, 100% 0, 100% 100%, 0 100%)".into());
        Self {
            background: default_background(),
            layers: vec![
                sun,
                ridge,
                hills,
                front,
                Layer::label(
                    "Edition",
                    [40., 32., 330., 26.],
                    13.,
                    "F I E L D    N O T E S     /     0 1",
                ),
                Layer::label("Headline", [36., 266., 510., 92.], 73., "Afterglow"),
                Layer::label(
                    "Caption",
                    [42., 356., 550., 30.],
                    16.,
                    "A journey through the Dolomites",
                ),
            ],
        }
    }
}
fn escape(s: &str) -> String {
    s.replace('&', "&amp;")
        .replace('<', "&lt;")
        .replace('>', "&gt;")
        .replace('"', "&quot;")
}
impl Project {
    fn markup(&self, fragment: bool) -> (String, String) {
        let (root, selector) = if fragment {
            (
                "<Component>\n<Box class=\"postcard\">",
                ".postcard { width: 640px; height: 420px;",
            )
        } else {
            ("<Window>", "Window {")
        };
        let mut xml = format!("{root}\n");
        let mut css = format!(
            "{selector}\n    position: relative;\n    overflow: hidden;\n    background: {};\n}}\n",
            self.background
        );
        let ids: std::collections::HashSet<_> =
            self.layers.iter().filter_map(|l| l.id.as_deref()).collect();
        for (i, l) in self.layers.iter().enumerate() {
            let id = l.id.clone().unwrap_or_else(|| {
                let mut candidate = format!("layer{i}");
                while ids.contains(candidate.as_str()) {
                    candidate.push('_');
                }
                candidate
            });
            let (attr, selector, animation) = if fragment {
                (
                    format!("class=\"postcard-{id}\""),
                    format!(".postcard-{id}"),
                    format!("postcard-move{i}"),
                )
            } else {
                (format!("id=\"{id}\""), format!("#{id}"), format!("move{i}"))
            };
            let attr = format!("{attr} data-name=\"{}\"", escape(&l.name));
            if let Some(text) = &l.text {
                writeln!(xml, "    <Text {attr}>{}</Text>", escape(text)).unwrap()
            } else if let Some(index) = l.asset {
                writeln!(xml, "    <Image {attr} src=\"asset{index}\"/>").unwrap()
            } else {
                writeln!(xml, "    <Box {attr}/>").unwrap()
            }
            writeln!(css, "\n{selector} {{\n    position: absolute;").unwrap();
            for (j, (key, n, basis)) in [
                ("left", l.x, WIDTH),
                ("top", l.y, HEIGHT),
                ("width", l.w, WIDTH),
                ("height", l.h, HEIGHT),
            ]
            .into_iter()
            .enumerate()
            {
                let (value, unit) = if l.pixels[j] {
                    (f64::from(n), "px")
                } else {
                    // Preserve a centipixel across repeated export/import cycles.
                    let pct = f64::from(n) * 100. / f64::from(basis);
                    ((pct * 10_000_000.).round() / 10_000_000., "%")
                };
                writeln!(css, "    {key}: {value}{unit};").unwrap();
            }
            writeln!(
                css,
                "    border-radius: {}px;\n    opacity: {};",
                l.radius, l.opacity
            )
            .unwrap();
            if l.hidden {
                css.push_str("    display: none;\n");
            }
            if l.text.is_some() {
                writeln!(
                    css,
                    "    color: {};\n    font-size: {}px;\n    font-weight: {};",
                    l.color, l.size, l.weight
                )
                .unwrap();
                if l.serif.unwrap_or(l.size > 32.) {
                    css.push_str("    font-family: serif;\n");
                }
            } else if l.asset.is_some() {
                css.push_str("    object-fit: cover;\n");
            } else {
                writeln!(css, "    background: {};", l.color).unwrap();
            }
            if let Some(clip) = &l.clip {
                writeln!(css, "    clip-path: {clip};").unwrap();
            }
            if !l.keys.is_empty() {
                writeln!(
                    css,
                    "    animation: {animation} 3s linear infinite;\n}}\n@keyframes {animation} {{"
                )
                .unwrap();
                for (&time, &(x, y)) in &l.keys {
                    writeln!(
                        css,
                        "    {}% {{ transform: translate({}px, {}px); }}",
                        time as f32 / 3.,
                        x - l.x,
                        y - l.y
                    )
                    .unwrap();
                }
            }
            css.push_str("}\n");
        }
        xml.push_str(if fragment {
            "    <Slot/>\n</Box>\n</Component>\n"
        } else {
            "</Window>\n"
        });
        (xml, css)
    }
    pub fn source(&self) -> (String, String) {
        self.markup(false)
    }
    pub fn view(&self) -> Result<Ui, String> {
        if self.layers.is_empty() || self.layers.len() > 128 {
            return Err("A project requires 1 to 128 layers".into());
        }
        if self.layers.iter().any(|l| {
            l.keys.keys().any(|&n| n > END)
                || l.w <= 0.
                || l.h <= 0.
                || l.size > 240.
                || l.size < 1.
                || !(0. ..=1.).contains(&l.opacity)
                || !(1. ..=1000.).contains(&l.weight)
                || (l.text.is_some() && l.asset.is_some())
                || l.id.as_ref().is_some_and(|s| !crate::source::identifier(s))
        }) {
            return Err("Invalid layer or keyframe".into());
        }
        let (xml, css) = self.source();
        let mut view = Ui::parse(&xml, &css)?;
        view.try_layout(WIDTH, HEIGHT)?;
        Ok(view)
    }
    pub fn export(&self, dir: &Path, assets: &[Vec<u8>]) -> Result<(), String> {
        self.view()?;
        let (xml, css) = self.source();
        let (fragment, external) = self.markup(true);
        if self
            .layers
            .iter()
            .filter_map(|l| l.asset)
            .any(|a| a >= assets.len())
        {
            return Err("Missing image asset".into());
        }
        // A bundle must open in both runtime and compiled hosts.
        canto_canvas::compiler::compile(&xml, &css)?;
        canto_canvas::compiler::compile(&fragment, &external)?;
        fs::create_dir(dir).map_err(|e| e.to_string())?;
        let write = |name: &str, b: &[u8]| fs::write(dir.join(name), b).map_err(|e| e.to_string());
        write("view.ui", xml.as_bytes())?;
        write("style.css", css.as_bytes())?;
        write("Postcard.ui", fragment.as_bytes())?;
        write("Postcard.css", external.as_bytes())?;
        for (i, data) in assets.iter().enumerate() {
            write(
                &format!(
                    "asset{i}.{}",
                    if data.starts_with(b"\x89PNG") {
                        "png"
                    } else {
                        "svg"
                    }
                ),
                data,
            )?;
        }
        write(
            "scene.canto",
            &serde_json::to_vec_pretty(self).map_err(|e| e.to_string())?,
        )
    }
}
#[test]
fn round_trip() {
    let mut p = Project::default();
    p.layers[5].text = Some("A < B & C".into());
    let loaded: Project = serde_json::from_slice(&serde_json::to_vec(&p).unwrap()).unwrap();
    let v = loaded.view().unwrap();
    assert_eq!(v.get("layer5").unwrap().text, "A < B & C");
    assert_eq!(loaded.layers[0].bounds(75).y, 46.);
}
