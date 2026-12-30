//! Project-local inspection without invoking Cargo or running application code.
use super::Result;
use canto_canvas::{compiler::Program, ui::Ui};
use serde_json::{Value, json};
use std::{fs, path::Path};

pub(super) struct View {
    pub ui: Ui,
    program: Program,
    data: Value,
    pub width: u32,
    pub height: u32,
}
impl View {
    pub fn load(view: &str, style: &str, options: &[&str]) -> Result<Self> {
        let mut size = None;
        let mut props = None;
        let (fields, rest) = options.as_chunks::<2>();
        for pair in fields {
            match pair {
                ["--size", value] if size.is_none() => size = Some(*value),
                ["--props", value] if props.is_none() => props = Some(*value),
                _ => return Err(format!("unexpected or repeated option {}", pair[0]).into()),
            }
        }
        if !rest.is_empty() {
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
        let program = Program::load(Path::new(view), Path::new(style))?;
        let mut ui = program.render(&data, None)?;
        ui.try_layout(width as f32, height as f32)?;
        Ok(Self {
            ui,
            width,
            height,
            program,
            data,
        })
    }
    pub fn interact(&mut self, file: &str) -> Result<Value> {
        let steps = serde_json::from_str(&fs::read_to_string(file)?)?;
        let mut report = self
            .ui
            .drive(&steps, Some((&self.program, &mut self.data)))?;
        report["props"] = self.data.clone();
        Ok(report)
    }
    pub fn open(self, watch: Option<(&str, &str)>) -> Result<()> {
        let model = canto_canvas::reactive::signal(self.data);
        let app = match watch {
            Some((view, css)) => self.program.live_app(model, view.into(), css.into()),
            None => self.program.app(model),
        };
        app.size(self.width, self.height)
            .title("Canto Preview")
            .run()?;
        Ok(())
    }
    pub fn snapshot(self, path: &str) -> Result<()> {
        use canto_canvas::{
            paint::Canvas,
            window::{Gpu, Scene},
        };
        use std::io::Write;
        if Path::new(path).extension().and_then(|s| s.to_str()) != Some("png") {
            return Err("expected a new .png path".into());
        }
        struct Preview(Canvas, Ui);
        impl Scene for Preview {
            fn render(&mut self, g: &Gpu, target: &wgpu::Texture, scale: f32) {
                self.0.frame(g, target, scale, |canvas, _| {
                    self.1.draw_at(canvas, std::time::Duration::ZERO, |_, _| {})
                })
            }
        }
        let mut png = Vec::new();
        canto_canvas::snapshot_to(&mut png, self.width, self.height, 1., |gpu| {
            Preview(Canvas::new(gpu), self.ui)
        })?;
        fs::File::create_new(path)?.write_all(&png)?;
        println!(
            "{}",
            json!({"output":path,"width":self.width,"height":self.height})
        );
        Ok(())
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

pub fn animate(view: &str, css: &str, path: &str, args: &[&str]) -> Result<()> {
    use canto_canvas::{AnimationExport, paint::Canvas, window::Gpu};
    if !matches!(
        Path::new(path).extension().and_then(|v| v.to_str()),
        Some("png" | "apng")
    ) {
        return Err("expected a new .png or .apng file".into());
    }
    let (pairs, tail) = args.as_chunks::<2>();
    if !tail.is_empty() {
        return Err("missing option value".into());
    }
    let (mut fps, mut frames) = (None, None);
    let mut options = vec![];
    for pair in pairs {
        match pair {
            ["--frames", value] if frames.is_none() => frames = Some(value.parse::<u32>()?),
            ["--fps", value] if fps.is_none() => fps = Some(value.parse::<u16>()?),
            ["--props" | "--size", _] => options.extend_from_slice(pair),
            _ => return Err(format!("unexpected or repeated option {}", pair[0]).into()),
        }
    }
    let frames = frames
        .filter(|v| (1..=36000).contains(v))
        .ok_or("expected --frames 1..36000")?;
    let fps = fps
        .filter(|v| (1..=240).contains(v))
        .ok_or("expected --fps 1..240")?;
    let View {
        mut ui,
        width,
        height,
        ..
    } = View::load(view, css, &options)?;
    let (gpu, _) = Gpu::try_new(&wgpu::Instance::default(), None)?;
    let mut canvas = Canvas::new(&gpu);
    AnimationExport {
        width,
        height,
        frames,
        fps,
    }
    .write_new(&gpu, path, |target, time| {
        canvas.frame(&gpu, target, 1., |c, _| ui.draw_at(c, time, |_, _| {}));
        Ok(())
    })?;
    println!(
        "{}",
        json!({"output":path,"width":width,"height":height,"frames":frames,"fps":fps})
    );
    Ok(())
}
