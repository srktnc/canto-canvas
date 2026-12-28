//! Local, versioned interchange of self-contained components. No executable hooks.
use super::Result;
use canto_canvas::compiler::Program;
use serde::{Deserialize, Serialize};
use std::{fs, io::Write, path::Path};

#[derive(Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
struct Bundle {
    format: u32,
    package: String,
    ui: String,
    css: String,
}
fn valid_id(id: &str) -> bool {
    let Some((name, version)) = id.split_once('@') else {
        return false;
    };
    name.len() <= 64
        && name.starts_with(|c: char| c.is_ascii_lowercase())
        && name
            .bytes()
            .all(|b| b.is_ascii_lowercase() || b.is_ascii_digit() || b == b'-')
        && version.split('.').count() == 3
        && version
            .split('.')
            .all(|part| part.parse::<u32>().is_ok_and(|n| n.to_string() == part))
}
impl Bundle {
    fn validate(&self, id: &str) -> Result<Program> {
        if self.format != 1 || self.package != id || !valid_id(id) {
            return Err("invalid component identity or format".into());
        }
        Ok(Program::parse(&self.ui, &self.css)?)
    }
}
fn read(path: &Path) -> Result<String> {
    if !path.is_file() || fs::metadata(path)?.len() > 8 * 1024 * 1024 {
        return Err(format!("expected a file up to 8 MiB: {}", path.display()).into());
    }
    Ok(fs::read_to_string(path)?)
}
fn load(dir: &Path, id: &str) -> Result<(Bundle, Program)> {
    if !valid_id(id) {
        return Err("expected name@major.minor.patch".into());
    }
    let file = dir.join(format!("{id}.canto.json"));
    if file.is_symlink() {
        return Err("component entries cannot be symlinks".into());
    }
    let entry: Bundle = serde_json::from_str(&read(&file)?)?;
    let program = entry.validate(id)?;
    Ok((entry, program))
}
pub(super) fn run(args: &[&str]) -> Result<()> {
    match args {
        ["add", dir, id, view, css] => {
            let item = Bundle {
                format: 1,
                package: id.to_string(),
                ui: read(Path::new(view))?,
                css: read(Path::new(css))?,
            };
            let program = item.validate(id)?;
            let bytes = serde_json::to_vec_pretty(&item)?;
            if bytes.len() > 8 * 1024 * 1024 {
                return Err("component bundle exceeds 8 MiB".into());
            }
            fs::create_dir_all(dir)?;
            let path = Path::new(dir).join(format!("{id}.canto.json"));
            fs::File::create_new(&path)?.write_all(&bytes)?;
            println!(
                "{}",
                serde_json::json!({"package":id,"path":path,"props":program.props_schema()})
            );
        }
        ["list", dir] => {
            let mut names = vec![];
            for entry in fs::read_dir(dir)? {
                let entry = entry?;
                if let Some(id) = entry
                    .file_name()
                    .to_str()
                    .and_then(|s| s.strip_suffix(".canto.json"))
                {
                    load(Path::new(dir), id)?;
                    names.push(id.to_owned());
                }
            }
            names.sort();
            println!("{}", serde_json::to_string(&names)?);
        }
        ["install", dir, id, out] => {
            let (bundle, program) = load(Path::new(dir), id)?;
            let path = Path::new(out);
            fs::create_dir(path)?;
            for (file, data) in [
                ("view.ui", bundle.ui),
                ("view.css", bundle.css),
                (
                    "props.schema.json",
                    serde_json::to_string_pretty(&program.props_schema())?,
                ),
                ("canto.lock", format!("{id}\n")),
            ] {
                fs::File::create_new(path.join(file))?.write_all(data.as_bytes())?;
            }
            println!("{}", serde_json::json!({"package":id,"installed":path}));
        }
        _ => return Err(super::HELP.into()),
    }
    Ok(())
}
