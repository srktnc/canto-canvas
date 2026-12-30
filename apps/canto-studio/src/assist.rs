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
    fn changes(&self, original: &Project) -> Result<Vec<serde_json::Value>, String> {
        let original = original.named()?;
        let mut edits = vec![];
        for layer in &self.layers {
            let Some(old) = original.layers.iter().find(|l| l.id == layer.id) else {
                edits.push(serde_json::json!({"id":layer.id,"added":layer}));
                continue;
            };
            let before = serde_json::json!(old);
            let after = serde_json::json!(layer);
            let mut fields = serde_json::Map::new();
            for key in before
                .as_object()
                .unwrap()
                .keys()
                .chain(after.as_object().unwrap().keys())
            {
                if before[key] != after[key] {
                    fields.insert(
                        key.clone(),
                        serde_json::json!({"before":before[key],"after":after[key]}),
                    );
                }
            }
            if !fields.is_empty() {
                edits.push(serde_json::json!({"id":layer.id,"fields":fields}));
            }
        }
        Ok(edits)
    }
    pub fn describe(&self, patch: Option<&Path>) -> Result<String, String> {
        let next = match patch {
            Some(file) => self.patched(file)?,
            None => self.named()?,
        };
        let mut result = serde_json::json!({"version":1,"time_unit":"centisecond","project":next,"operations":["text","fill","opacity","geometry","visible","key","add"]});
        if patch.is_some() {
            result["changes"] = serde_json::Value::Array(next.changes(self)?);
            result["validatedBoards"] = serde_json::json!(next.boards);
        }
        serde_json::to_string_pretty(&result).map_err(|e| e.to_string())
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
    pub(super) fn propose(&self, text: &str) -> Result<Self, String> {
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
        let mut preview = next.view()?;
        for &[width, height] in &next.boards[1..] {
            preview
                .try_layout(width.into(), height.into())
                .map_err(|error| format!("{width}x{height}: {error}"))?;
        }
        if next.changes(self)?.is_empty() {
            return Err("patch makes no changes".into());
        }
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
        self.review_changes(project, "Patch")
    }
    pub fn review_changes(&mut self, project: Project, label: &str) -> Result<(), String> {
        let mut draft = draft::Draft::new(&project)?;
        let changes = project.changes(&self.project)?;
        let first = changes[0]["id"].as_str().ok_or("missing patch target")?;
        draft.reveal(first);
        draft.review = Some(format!(
            "{label} preview · {} layer(s) changed · {} board(s) checked · First change: {first}",
            changes.len(),
            project.boards.len()
        ));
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

#[test]
fn review_reports_exact_changes_and_undo_is_a_single_step() {
    let mut s = Studio::new();
    let file = Path::new(env!("CARGO_MANIFEST_DIR")).join("scenes/Evening.patch.json");
    let before = s.project.source();
    let report: serde_json::Value =
        serde_json::from_str(&s.project.describe(Some(&file)).unwrap()).unwrap();
    assert_eq!(
        report["validatedBoards"].as_array().unwrap().len(),
        s.project.boards.len()
    );
    let changes = report["changes"].as_array().unwrap();
    assert!(
        changes
            .iter()
            .any(|e| e["id"] == "clock" && e["added"]["text"] == "22:04")
    );
    assert!(
        changes
            .iter()
            .any(|e| e["fields"]["text"]["after"] == "Nightfall")
    );
    assert!(
        s.project
            .propose(r#"[{"op":"opacity","id":"layer0","value":1.0}]"#)
            .is_err()
    );
    s.review_patch(&file).unwrap();
    assert_eq!(before, s.project.source());
    assert!(s.draft.as_ref().unwrap().review.is_some());
    s.apply_source();
    let after = s.project.source();
    assert_ne!(before, after);
    assert_eq!(s.undo.len(), 1);
    s.restore(true);
    assert_eq!(before, s.project.source());
    s.restore(false);
    assert_eq!(after, s.project.source());
}
