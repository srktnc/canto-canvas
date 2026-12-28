//! Project-local inspection without invoking Cargo or running application code.
use super::Result;
use canto_canvas::{compiler::Program, ui::Ui};
use serde_json::{Value, json};
use std::{fs, path::Path};

pub(super) struct View {
    pub ui: Ui,
    pub width: u32,
    pub height: u32,
}
impl View {
    pub fn load(view: &str, style: &str, options: &[&str]) -> Result<Self> {
        let mut size = None;
        let mut props = None;
        let mut fields = options.chunks_exact(2);
        for pair in &mut fields {
            match pair {
                ["--size", value] if size.is_none() => size = Some(*value),
                ["--props", value] if props.is_none() => props = Some(*value),
                _ => return Err(format!("unexpected or repeated option {}", pair[0]).into()),
            }
        }
        if !fields.remainder().is_empty() {
            return Err("missing option value".into());
        }
        let (w, h) = size
            .unwrap_or("1160x740")
            .split_once('x')
            .ok_or("expected WIDTHxHEIGHT")?;
        let (width, height) = (w.parse::<u32>()?, h.parse::<u32>()?);
        if !(1..=8192).contains(&width)
            || !(1..=8192).contains(&height)
            || width * height > 16_777_216
        {
            return Err("invalid viewport dimensions".into());
        }
        let data = if let Some(file) = props {
            serde_json::from_str(&fs::read_to_string(file)?)?
        } else {
            json!({})
        };
        let mut ui = Program::load(Path::new(view), Path::new(style))?.render(&data, None)?;
        ui.try_layout(width as f32, height as f32)?;
        Ok(Self { ui, width, height })
    }
    pub fn tree(&self) -> Value {
        let nodes:Vec<_>=self.ui.elements().iter().enumerate().map(|(index,el)|{
      let b=el.bounds;
      json!({"index":index,"parent":el.parent_index(),"id":el.id,"tag":el.tag,"text":el.text,"bounds":[b.x,b.y,b.w,b.h],"style":self.ui.computed(index),"checked":el.checked,"value":el.value})
    }).collect();
        json!({"width":self.width,"height":self.height,"nodes":nodes})
    }
}

pub fn check(view: &str, css: &str) -> Result<()> {
    use canto_canvas::compiler::{compile_file, diagnostic::corrected_stylesheet};
    let (view, css) = (Path::new(view), Path::new(css));
    match compile_file(view, css) {
        Ok(generated) => println!(
            "{}",
            json!({"ok":true,"dependencies":generated.dependencies,"diagnostics":[]})
        ),
        Err(message) => {
            let corrections = corrected_stylesheet(view, css)
                .map(|(_, edits)| edits)
                .unwrap_or_default();
            println!(
                "{}",
                json!({"ok":false,"view":view,"style":css,"diagnostics":[{"message":message}],"corrections":corrections})
            );
            return Err("validation failed".into());
        }
    }
    Ok(())
}
pub fn fix(view: &str, css: &str, out: &str) -> Result<()> {
    use std::io::Write;
    let (copy, edits) =
        canto_canvas::compiler::diagnostic::corrected_stylesheet(Path::new(view), Path::new(css))?;
    if Path::new(out).extension().and_then(|s| s.to_str()) != Some("css") {
        return Err("expected a new .css path".into());
    }
    fs::File::create_new(out)?.write_all(copy.as_bytes())?;
    println!("{}", json!({"output":out,"corrections":edits}));
    Ok(())
}
