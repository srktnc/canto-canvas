//! Explicit, local model interchange. No model credentials or network access.
use super::*;
use serde::Deserialize;

#[derive(Deserialize)]
#[serde(tag = "op", rename_all = "snake_case", deny_unknown_fields)]
enum Edit {
    Text {
        id: String,
        text: String,
    },
    Fill {
        id: String,
        color: String,
    },
    Geometry {
        id: String,
        rect: [f32; 4],
    },
    Opacity {
        id: String,
        value: f32,
    },
    Visible {
        id: String,
        visible: bool,
    },
    Key {
        id: String,
        time: u16,
        at: [f32; 2],
    },
    Add {
        id: String,
        rect: [f32; 4],
        color: String,
        text: Option<String>,
    },
}
fn ink(color: String) -> Result<String, String> {
    let Some(hex) = color.strip_prefix('#') else {
        return Err("expected hex color".into());
    };
    if !matches!(hex.len(), 6 | 8) || !hex.bytes().all(|b| b.is_ascii_hexdigit()) {
        return Err("expected #RRGGBB or #RRGGBBAA".into());
    }
    Ok(color)
}
fn geometry([x, y, w, h]: [f32; 4]) -> Result<(), String> {
    if !(w > 0. && h > 0.)
        || [x, y, w, h]
            .iter()
            .any(|v| !v.is_finite() || v.abs() > 1_000_000.)
    {
        return Err("invalid geometry".into());
    }
    Ok(())
}
impl Project {
    fn named(&self) -> Result<Self, String> {
        let view = self.view()?;
        let mut project = self.clone();
        for (layer, el) in project
            .layers
            .iter_mut()
            .zip(view.elements().iter().skip(1))
        {
            layer.id = Some(el.id.clone())
        }
        Ok(project)
    }
    pub fn describe(&self) -> Result<String, String> {
        serde_json::to_string_pretty(&serde_json::json!({"version":1,"time_unit":"centisecond","project":self.named()?,"operations":["text","fill","opacity","geometry","visible","key","add"]})).map_err(|e|e.to_string())
    }
    fn edit(&mut self, op: Edit) -> Result<(), String> {
        let find = |id: &str| {
            self.layers
                .iter()
                .position(|layer| layer.id.as_deref() == Some(id))
                .ok_or_else(|| format!("unknown layer {id}"))
        };
        match op {
            Edit::Add {
                id,
                rect,
                color,
                text,
            } => {
                if self.layers.len() >= 128 || !source::identifier(&id) || find(&id).is_ok() {
                    return Err("invalid or duplicate layer ID or full board".into());
                }
                geometry(rect)?;
                let mut layer = Layer::new(&id, rect, &ink(color)?);
                layer.id = Some(id);
                layer.text = text;
                self.layers.push(layer);
            }
            Edit::Text { id, text } => {
                let index = find(&id)?;
                let value = self.layers[index]
                    .text
                    .as_mut()
                    .ok_or("expected a text layer")?;
                *value = text;
            }
            Edit::Fill { id, color } => {
                let index = find(&id)?;
                if self.layers[index].asset.is_some() {
                    return Err("image layers cannot be recolored".into());
                }
                self.layers[index].color = ink(color)?;
                self.propagate(index);
            }
            Edit::Geometry { id, rect } => {
                geometry(rect)?;
                let index = find(&id)?;
                let l = &mut self.layers[index];
                let [x, y, w, h] = rect;
                l.translate(x - l.x, y - l.y);
                l.w = w;
                l.h = h;
            }
            Edit::Opacity { id, value } => {
                let index = find(&id)?;
                self.layers[index].opacity = value;
                self.propagate(index);
            }
            Edit::Visible { id, visible } => {
                let index = find(&id)?;
                self.layers[index].hidden = !visible
            }
            Edit::Key {
                id,
                time,
                at: [x, y],
            } => {
                let index = find(&id)?;
                geometry([x, y, 1., 1.])?;
                self.layers[index].keys.insert(time, (x, y));
            }
        }
        Ok(())
    }
    fn propagate(&mut self, index: usize) {
        if let Some(link) = self.layers[index].link {
            let base = self.layers[index].clone();
            for layer in &mut self.layers {
                if layer.link == Some(link) {
                    layer.copy_appearance(&base)
                }
            }
        }
    }
    fn propose(&self, text: &str) -> Result<Self, String> {
        let edits: Vec<Edit> = serde_json::from_str(text).map_err(|e| e.to_string())?;
        if !(1..=256).contains(&edits.len()) {
            return Err("expected 1 to 256 edits".into());
        }
        let mut next = self.named()?;
        for (i, edit) in edits.into_iter().enumerate() {
            next.edit(edit)
                .map_err(|e| format!("edit {}: {e}", i + 1))?;
        }
        next.reflow();
        next.view()?;
        let (xml, css) = next.source();
        Project::from_sources(&xml, &css)?;
        Ok(next)
    }
    pub fn patched(&self, path: &Path) -> Result<Self, String> {
        if fs::metadata(path).map_err(|e| e.to_string())?.len() > 1_048_576 {
            return Err("patch exceeds 1 MiB".into());
        }
        self.propose(&fs::read_to_string(path).map_err(|e| e.to_string())?)
    }
}
impl Studio {
    pub fn review_patch(&mut self, path: &Path) -> Result<(), String> {
        let project = self.project.patched(path)?;
        let draft = draft::Draft::new(&project)?;
        self.playing = None;
        self.drag = None;
        self.draft = Some(draft);
        Ok(())
    }
}
#[test]
fn complete_patch_is_atomic_and_round_trips() {
    let mut s = Studio::new();
    let before = s.project.source();
    let patch = include_str!("../scenes/Evening.patch.json");
    let project = s.project.propose(patch).unwrap();
    assert_eq!(project.layers[5].text.as_deref(), Some("Nightfall"));
    assert!(project.layers.len() > s.project.layers.len());
    for bad in [
        r#"[{"op":"text","id":"layer5","text":"discard"},{"op":"opacity","id":"absent","value":0}]"#,
        r##"[{"op":"fill","id":"layer0","color":"#ffffff;display:none"}]"##,
        r#"[{"op":"key","id":"layer0","time":301,"at":[0,0]}]"#,
    ] {
        assert!(s.project.propose(bad).is_err())
    }
    assert_eq!(s.project.source(), before);
    s.draft = Some(draft::Draft::new(&project).unwrap());
    s.apply_source();
    assert_eq!(s.project.source(), project.source());
    s.restore(true);
    assert_eq!(s.project.source(), before);
}
