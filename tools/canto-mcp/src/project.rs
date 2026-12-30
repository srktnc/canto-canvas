//! The host chooses a closed set of local files once, before serving any requests.
use super::*;
use std::{
    collections::BTreeMap,
    fs::File,
    path::{Path, PathBuf},
};

pub(super) fn load(args: &[PathBuf]) -> Result<Option<Program>, String> {
    if args.is_empty() {
        return Ok(None);
    }
    let [option, entry, style, includes @ ..] = args else {
        return Err("expected --project VIEW.ui STYLE.css [INCLUDE.ui ...]".into());
    };
    if option != Path::new("--project") || includes.len() > 62 {
        return Err("expected one project with at most 62 includes".into());
    }
    let canonical = |p: &Path| p.canonicalize().map_err(|e| e.to_string());
    let entry = canonical(entry)?;
    let root = entry.parent().ok_or("invalid project root")?;
    let mut remaining = MAX_LINE;
    let mut read = |p: &Path, extension: &str| -> Result<(PathBuf, String), String> {
        let path = canonical(p)?;
        let name = path
            .strip_prefix(root)
            .map_err(|_| "outside the project root")?;
        if !path.is_file() || path.extension().and_then(|e| e.to_str()) != Some(extension) {
            return Err(format!("expected a regular .{extension} file"));
        }
        let mut text = String::new();
        File::open(&path)
            .and_then(|f| f.take(remaining + 1).read_to_string(&mut text))
            .map_err(|e| e.to_string())?;
        remaining = remaining
            .checked_sub(text.len() as u64)
            .ok_or("project exceeds 256 KiB")?;
        Ok((name.to_owned(), text))
    };
    let (_, css) = read(style, "css")?;
    let (name, ui) = read(&entry, "ui")?;
    let mut sources = BTreeMap::from([(name.clone(), ui)]);
    for file in includes {
        let (key, value) = read(file, "ui")?;
        if sources.insert(key, value).is_some() {
            return Err("duplicate project source".into());
        }
    }
    Program::from_sources(&name, css, sources).map(Some)
}

#[test]
fn approved_inputs_are_isolated_snapshots() {
    let dir = std::env::temp_dir().join(format!("canto-mcp-project-{}", std::process::id()));
    std::fs::create_dir_all(dir.join("child")).unwrap();
    let files = ["--project", "view.ui", "view.css", "child/card.ui"];
    let paths = files.map(|f| {
        if f.starts_with("--") {
            PathBuf::from(f)
        } else {
            dir.join(f)
        }
    });
    std::fs::write(&paths[1], "<Window><Include src='child/card.ui'/></Window>").unwrap();
    std::fs::write(&paths[2], "Text{width:60px}").unwrap();
    std::fs::write(
        &paths[3],
        "<Component props='title:String'><Text>{title}</Text></Component>",
    )
    .unwrap();
    assert!(load(&paths[..3]).is_err());
    let mut session = Session {
        project: load(&paths).unwrap(),
        ..Default::default()
    };
    std::fs::write(&paths[3], "<Include src='../view.ui'/>").unwrap();
    assert!(load(&paths).is_err());
    std::fs::remove_dir_all(dir).unwrap();
    let request = json!({"name":"canto_validate_project","arguments":{"props":{"title":"hi"}}});
    assert!(Session::default().call(&request).is_err());
    assert_eq!(session.call(&request).unwrap()["nodes"], 2);
    assert!(session.view.is_none());
    assert!(
        session
            .call(&json!({"name":"canto_validate_project","arguments":{"path":"/tmp"}}))
            .is_err()
    );
}
