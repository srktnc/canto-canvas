//! Local data-only extensions. The command vocabulary uses the patch validator.
use super::*;
use serde::Deserialize;
use serde_json::Value;

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Command {
    version: u8,
    name: String,
    edits: Vec<Value>,
}
impl Command {
    fn parse(data: &[u8]) -> Result<Self, String> {
        let plugin: Self = serde_json::from_slice(data).map_err(|e| e.to_string())?;
        if plugin.version != 1 || !source::identifier(&plugin.name) || plugin.name.len() > 48 {
            return Err("Expected plugin version 1 and a short identifier".into());
        }
        if !(1..=32).contains(&plugin.edits.len())
            || plugin
                .edits
                .iter()
                .any(|op| op.get("id").and_then(Value::as_str) != Some("$selected"))
        {
            return Err("Expected 1–32 edits targeting $selected".into());
        }
        Ok(plugin)
    }
    fn expand(&self, studio: &Studio) -> Result<String, String> {
        if self.edits.len() * studio.selection.len() > 256 {
            return Err("Plugin exceeds 256 edits".into());
        }
        let mut edits = Vec::new();
        for &index in &studio.selection {
            let id = &studio
                .view
                .elements()
                .get(index + 1)
                .ok_or("Missing selected layer")?
                .id;
            for mut op in self.edits.clone() {
                op["id"] = Value::String(id.clone());
                edits.push(op);
            }
        }
        serde_json::to_string(&edits).map_err(|e| e.to_string())
    }
}
#[derive(Default)]
pub struct Registry {
    entries: Vec<Command>,
    current: usize,
}
impl Registry {
    pub fn load(&mut self, path: &Path) -> Result<(), String> {
        use std::io::Read;
        if self.entries.len() >= 8 {
            return Err("Maximum eight commands".into());
        }
        let mut data = vec![];
        let file = fs::File::open(path).map_err(|e| e.to_string())?;
        if !file.metadata().map_err(|e| e.to_string())?.is_file() {
            return Err("Expected a plugin file".into());
        }
        file.take(65537)
            .read_to_end(&mut data)
            .map_err(|e| e.to_string())?;
        if data.len() > 65536 {
            return Err("Command exceeds 64 KiB".into());
        }
        let command = Command::parse(&data)?;
        if self.entries.iter().any(|c| c.name == command.name) {
            return Err("Duplicate command name".into());
        }
        self.entries.push(command);
        Ok(())
    }
    pub fn invoke(&mut self, studio: &mut Studio, cycle: bool) -> Result<(), String> {
        if self.entries.is_empty() {
            return Err("Load a command with --plugin FILE".into());
        }
        if cycle {
            self.current = (self.current + 1) % self.entries.len();
            studio.message = format!("F10 previews {}", self.entries[self.current].name);
        } else {
            let command = &self.entries[self.current];
            let project = studio.project.propose(&command.expand(studio)?)?;
            studio.review_changes(project, &command.name)?;
        }
        Ok(())
    }
}

#[test]
fn probe_296_plugin() {
    let command = Command::parse(include_bytes!("../plugins/dim.json")).unwrap();
    assert!(Command::parse(br#"{"version":2,"name":"bad","edits":[]}"#).is_err());
    let mut studio = Studio::new();
    studio.toggle(1);
    let before = studio.project.source();
    super::authoring::measure(296, "expand_plugin_for_selection", || {
        command.expand(&studio).unwrap()
    });
    let mut registry = Registry {
        entries: vec![command],
        current: 0,
    };
    registry.invoke(&mut studio, false).unwrap();
    assert_eq!(before, studio.project.source());
    assert!(studio.draft.is_some());
    studio.apply_source();
    assert_eq!(studio.project.layers[0].opacity, 0.5);
    assert_eq!(studio.project.layers[1].opacity, 0.5);
    studio.restore(true);
    assert_eq!(before, studio.project.source());
}
