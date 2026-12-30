//! Command line entry point for projects created with canto new.
mod compare;
mod lsp;
mod reference;
mod registry;
mod tools;
use canto_canvas::compiler;
use std::{
    env, fs,
    io::{self, BufRead, BufReader, Write},
    path::{Path, PathBuf},
    process::{Child, Command, ExitCode, Stdio},
    thread,
    time::{Duration, SystemTime},
};

const HELP: &str = "Canto Canvas
  canto new DIRECTORY [--template counter|controls] [--theme dark|light]
  canto component FILE.ui
  canto check [VIEW.ui STYLE.css] [--json]
  canto check VIEW.rjx --json
  canto fix VIEW.ui STYLE.css --out NEW.css
  canto check VIEW.ui STYLE.css --sizes 320x600,1440x900 --props data.json
  canto interact VIEW.ui STYLE.css STEPS.json [--props data.json] [--size 960x640]
  canto compare REFERENCE.png ACTUAL.png [--tolerance N] [--max-changed N] [--diff NEW.png]
  canto docs [quick|ui|css|runtime|all|Button|Slider]
  canto registry add DIRECTORY name@1.0.0 VIEW.ui STYLE.css
  canto registry list DIRECTORY
  canto registry install DIRECTORY name@1.0.0 NEW_FOLDER
  canto recipe [mixer|queue|settings|library]
  canto schema [VIEW.ui STYLE.css]
  canto open VIEW.ui STYLE.css [--watch] [--props data.json] [--size 960x640]
  canto animate VIEW.ui STYLE.css NEW.png --frames 120 --fps 30 [--props data.json] [--size 960x640]
  canto snapshot VIEW.ui STYLE.css NEW.png [--props data.json] [--size 960x640]
  canto tree VIEW.ui STYLE.css [--props data.json] [--size 960x640]
  canto compile VIEW.ui STYLE.css OUTPUT.rs
  canto rjx VIEW.rjx [BASE.css] print generated Rust for a markup component
  canto dev                   rebuild and relaunch on source changes
  canto build                 release build
  canto test                  run project tests
  canto preview [OUTPUT.png]  render an offscreen preview
  canto inspect               run with the inspector open
  canto lsp                   language server on stdin/stdout";

type Result<T> = std::result::Result<T, Box<dyn std::error::Error>>;

// Never bake a dependency on the package cache into a generated project.
// cargo install from the registry may leave a valid source tree there.
fn source_checkout(explicit: Option<PathBuf>, built_in: &Path) -> Result<Option<PathBuf>> {
    let Some(dir) = explicit.or_else(|| {
        built_in
            .join(".git")
            .exists()
            .then(|| built_in.to_path_buf())
    }) else {
        return Ok(None);
    };
    if !dir.join("Cargo.toml").is_file() || !dir.join("src/lib.rs").is_file() {
        return Err(format!("invalid CANTO_PATH: {}", dir.display()).into());
    }
    Ok(Some(dir.canonicalize()?))
}

struct Starter {
    model: &'static str,
    view: &'static str,
    css: String,
}
fn starter(options: &[&str]) -> Result<Starter> {
    let (mut template, mut theme) = (None, None);
    for pair in options.chunks(2) {
        match pair {
            ["--template", name] if template.is_none() => template = Some(*name),
            ["--theme", name] if theme.is_none() => theme = Some(*name),
            _ => return Err(HELP.into()),
        }
    }
    let (model, view) = match template.unwrap_or("counter") {
        "counter" => (
            include_str!("templates/counter.rs.in"),
            include_str!("templates/app.ui"),
        ),
        "controls" => (
            include_str!("templates/controls.rs.in"),
            include_str!("templates/controls.ui"),
        ),
        other => return Err(format!("unknown template {other}").into()),
    };
    let mut css = include_str!("templates/style.css").to_owned();
    match theme.unwrap_or("dark") {
        "light" => css.push_str(include_str!("templates/light.css")),
        "dark" => (),
        other => return Err(format!("unknown theme {other}").into()),
    }
    let tokens = if theme == Some("light") {
        canto_canvas::shadcn::LIGHT
    } else {
        canto_canvas::shadcn::DARK
    };
    let css = tokens.application(&css);
    Ok(Starter { model, view, css })
}
fn component(path: &Path) -> Result<()> {
    if path.extension().and_then(|ext| ext.to_str()) != Some("ui") {
        return Err("expected a .ui file".into());
    }
    fs::File::create_new(path)?.write_all(include_bytes!("templates/component.ui"))?;
    Ok(())
}

fn new_project(dir: &Path, starter: Starter) -> Result<()> {
    let name = dir
        .file_name()
        .and_then(|n| n.to_str())
        .ok_or("expected a directory name")?;
    if !name.starts_with(|c: char| c.is_ascii_alphabetic())
        || !name
            .bytes()
            .all(|c| c.is_ascii_alphanumeric() || c == b'_' || c == b'-')
    {
        return Err(
            "project names start with a letter and contain letters, digits, '_' or '-'".into(),
        );
    }
    let local = source_checkout(
        env::var_os("CANTO_PATH").map(PathBuf::from),
        &Path::new(env!("CARGO_MANIFEST_DIR")).join("../.."),
    )?;
    let dep = if let Some(dir) = &local {
        format!("{{ path = {} }}", serde_json::to_string(dir)?)
    } else {
        format!("\"={}\"", env!("CARGO_PKG_VERSION"))
    };
    let manifest = format!(
        r#"[package]
name = "{name}"
version = "0.1.0"
edition = "2024"
publish = false

[workspace]

[dependencies]
canto-canvas = {dep}
wgpu = "31.0.1"
winit = "0.30.12"

[build-dependencies]
canto-canvas = {dep}

[profile.dev]
debug = 0
"#
    );
    fs::create_dir(dir)?;
    fs::create_dir(dir.join("src"))?;
    // Seed resolution with the engine checkout's versions. Cargo prunes
    // optional packages and adds the application's package ID on first build.
    if let Some(path) = local
        && path.join("Cargo.lock").is_file()
    {
        fs::copy(path.join("Cargo.lock"), dir.join("Cargo.lock"))?;
    }
    for (file, text) in [
        ("Cargo.toml", manifest.as_str()),
        (".gitignore", "/target\n/preview.png\n"),
        ("build.rs", include_str!("templates/build.rs.in")),
        ("src/main.rs", include_str!("templates/main.rs.in")),
        ("src/model.rs", starter.model),
        ("app.ui", starter.view),
        ("style.css", starter.css.as_str()),
    ] {
        fs::write(dir.join(file), text)?;
    }
    println!(
        "Created {}. Run cargo run from the new directory.",
        dir.display()
    );
    Ok(())
}

fn cargo() -> Command {
    Command::new(env::var_os("CARGO").unwrap_or_else(|| "cargo".into()))
}

fn run(args: &[&str]) -> Result<()> {
    let status = cargo().args(args).status()?;
    if !status.success() {
        return Err(format!("cargo {} failed ({status})", args[0]).into());
    }
    Ok(())
}

// Resolve the actual executable instead of assuming a target directory,
// platform-specific binary name, or host architecture.
fn build_dev() -> Result<PathBuf> {
    let mut child = cargo()
        .args(["build", "--message-format=json-render-diagnostics"])
        .stdout(Stdio::piped())
        .spawn()?;
    let mut binary = None;
    for line in BufReader::new(child.stdout.take().unwrap()).lines() {
        let line = line?;
        if let Ok(message) = serde_json::from_str::<serde_json::Value>(&line)
            && message["reason"] == "compiler-artifact"
            && message["target"]["kind"][0] == "bin"
            && let Some(path) = message["executable"].as_str()
        {
            binary = Some(PathBuf::from(path));
        }
    }
    if !child.wait()?.success() {
        return Err("development build failed".into());
    }
    binary.ok_or_else(|| "no binary in this project".into())
}

fn sources(root: &Path, out: &mut Vec<(PathBuf, SystemTime)>) -> io::Result<()> {
    for item in fs::read_dir(root)? {
        let item = item?;
        let path = item.path();
        if item.file_type()?.is_dir() {
            if !matches!(
                item.file_name().to_str(),
                Some("target" | ".git" | "node_modules")
            ) {
                sources(&path, out)?;
            }
        } else if matches!(
            path.extension().and_then(|s| s.to_str()),
            Some("ui" | "css" | "rs" | "toml")
        ) {
            out.push((path, item.metadata()?.modified()?));
        }
    }
    Ok(())
}
fn revision() -> io::Result<Vec<(PathBuf, SystemTime)>> {
    let mut sources_list = vec![];
    sources(Path::new("."), &mut sources_list)?;
    sources_list.sort();
    Ok(sources_list)
}

struct Running(Child);
impl Drop for Running {
    fn drop(&mut self) {
        let _ = self.0.kill();
        let _ = self.0.wait();
    }
}

fn dev() -> Result<()> {
    let mut previous = revision()?;
    let mut app = Running(Command::new(build_dev()?).spawn()?);
    loop {
        thread::sleep(Duration::from_millis(400));
        if let Some(status) = app.0.try_wait()? {
            if !status.success() {
                return Err(format!("application exited with {status}").into());
            }
            return Ok(());
        }
        let current = revision()?;
        if previous == current {
            continue;
        }
        previous = current;
        match build_dev() {
            Ok(exe) => {
                app = Running(Command::new(exe).spawn()?);
            }
            Err(e) => eprintln!("{e}. The last working build is still running."),
        }
    }
}

fn cli() -> Result<()> {
    let args = env::args().skip(1).collect::<Vec<_>>();
    let args: Vec<_> = args.iter().map(String::as_str).collect();
    match args.as_slice() {
        [] | ["--help" | "-h" | "help"] => println!("{HELP}"),
        ["--version" | "-V"] => println!("canto {}", env!("CARGO_PKG_VERSION")),
        ["new", path, options @ ..] => new_project(Path::new(path), starter(options)?)?,
        ["component", path] => component(Path::new(path))?,
        ["check", view, "--json"] if view.ends_with(".rjx") => {
            let src = fs::read_to_string(view)?;
            match compiler::compile_rjx(&src) {
                Ok(generated) => println!(
                    "{}",
                    serde_json::json!({"ok":true,"format":"rjx","rustBytes":generated.rust.len(),"cssBytes":generated.css.len(),"diagnostics":[]})
                ),
                Err(error) => {
                    let (code, hint) = if error.contains("unknown field")
                        || error.contains("unknown text binding")
                    {
                        (
                            "RJX_BINDING",
                            "Declare a typed prop or state field before view.",
                        )
                    } else if error.contains("expected") && error.contains("literal") {
                        ("RJX_TYPE", "Use a literal matching the field type.")
                    } else if error.contains("mutable state") {
                        (
                            "RJX_STATE",
                            "Declare the event target with state and an initializer.",
                        )
                    } else {
                        (
                            "RJX_COMPILE",
                            "Check the single view root, attributes and scoped CSS.",
                        )
                    };
                    println!(
                        "{}",
                        serde_json::json!({"ok":false,"format":"rjx","diagnostics":[{"code":code,"message":error,"hint":hint}]})
                    );
                    return Err(error.into());
                }
            }
        }
        ["check", "--json"] => tools::check("app.ui", "style.css")?,
        ["check", view, css, "--json"] => tools::check(view, css)?,
        ["fix", view, css, "--out", out] => tools::fix(view, css, out)?,
        ["check", view, css, "--sizes", sizes, "--props", file] => {
            let program = compiler::Program::load(Path::new(view), Path::new(css))?;
            let data = serde_json::from_str(&fs::read_to_string(file)?)?;
            let mut ui = program.render(&data, None)?;
            for spec in sizes.split(',') {
                let (w, h) = spec.split_once('x').ok_or("expected WIDTHxHEIGHT")?;
                let (w, h) = (w.parse::<u16>()?, h.parse::<u16>()?);
                if w == 0 || h == 0 {
                    return Err("dimensions must be positive".into());
                }
                ui.try_layout(w as f32, h as f32)
                    .map_err(|e| format!("{spec}: {e}"))?;
                println!("{spec}: {} nodes", ui.elements().len());
            }
        }
        ["check"] | ["check", _, _] => {
            let view = Path::new(args.get(1).copied().unwrap_or("app.ui"));
            let css = Path::new(args.get(2).copied().unwrap_or("style.css"));
            let generated = compiler::compile_file(view, css)?;
            println!("Validated {} input files", generated.dependencies.len());
        }
        ["open", view, css, options @ ..] => {
            let watch = options.first() == Some(&"--watch");
            tools::View::load(view, css, &options[usize::from(watch)..])?
                .open(watch.then_some((view, css)))?
        }
        ["animate", view, css, out, options @ ..] => tools::animate(view, css, out, options)?,
        ["snapshot", view, css, out, options @ ..] => {
            tools::View::load(view, css, options)?.snapshot(out)?
        }
        ["docs"] => print!("{}", reference::reference("quick")?),
        ["docs", topic] => print!("{}", reference::reference(topic)?),
        ["interact", view, css, steps, args @ ..] => {
            println!("{}", tools::View::load(view, css, args)?.interact(steps)?)
        }
        ["compare", reference, actual, args @ ..] => compare::run(reference, actual, args)?,
        ["registry", args @ ..] => registry::run(args)?,
        ["recipe"] => println!("{}", serde_json::json!(compiler::recipes::NAMES)),
        ["recipe", name] => println!(
            "{}",
            compiler::recipes::recipe(name).ok_or("unknown recipe")?
        ),
        ["schema"] => println!("{}", compiler::schema::catalog()),
        ["schema", view, css] => println!(
            "{}",
            compiler::Program::load(Path::new(view), Path::new(css))?.props_schema()
        ),
        ["tree", view, css, options @ ..] => {
            println!("{}", tools::View::load(view, css, options)?.tree())
        }
        ["rjx", view, css] => {
            let generated = compiler::compile_rjx_styled(
                &fs::read_to_string(view)?,
                &fs::read_to_string(css)?,
            )?;
            print!("{}", generated.rust);
        }
        ["rjx", view] => {
            let generated = compiler::compile_rjx(&fs::read_to_string(view)?)?;
            print!("{}", generated.rust);
        }
        ["compile", view, css, out] => {
            let output = Path::new(out);
            if output.extension() != Some(std::ffi::OsStr::new("rs")) {
                return Err("output must be a .rs file".into());
            }
            if output.exists()
                && !fs::read_to_string(output)?.starts_with("// Generated by Canto Canvas.")
            {
                return Err("refusing to overwrite a non-generated Rust file".into());
            }
            compiler::compile_to(Path::new(view), Path::new(css), output)?;
            println!("Generated {}", output.display());
        }
        ["test"] => run(&["test"])?,
        ["build"] => run(&["build", "--release"])?,
        ["inspect"] => run(&["run", "--", "--inspect"])?,
        ["preview"] | ["preview", _] => run(&[
            "run",
            "--",
            "--snapshot",
            args.get(1).copied().unwrap_or("preview.png"),
        ])?,
        ["dev"] => dev()?,
        ["lsp"] => lsp::run(io::stdin().lock(), io::stdout().lock())?,
        _ => return Err(HELP.into()),
    }
    Ok(())
}
fn main() -> ExitCode {
    match cli() {
        Ok(()) => ExitCode::SUCCESS,
        Err(error) => {
            eprintln!("canto: {error}");
            ExitCode::FAILURE
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn validate_starter_combinations_and_reject_bad_flags() {
        for name in ["counter", "controls"] {
            for theme in ["dark", "light"] {
                let app = starter(&["--theme", theme, "--template", name]).unwrap();
                compiler::compile(app.view, &app.css).unwrap();
            }
        }
        assert!(starter(&["--template", "typo"]).is_err());
        assert!(starter(&["--theme", "dark", "--theme", "light"]).is_err());
        assert!(starter(&["--theme"]).is_err());
        compiler::compile(include_str!("templates/component.ui"), "").unwrap();
    }

    #[test]
    fn registry_installs_and_relocated_binaries_use_a_version_dependency() {
        let isolated = Path::new(env!("CARGO_MANIFEST_DIR")).join("src/templates");
        assert!(source_checkout(None, &isolated).unwrap().is_none());
        assert!(source_checkout(Some(isolated.clone()), &isolated).is_err());
        let package = PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../..");
        assert_eq!(
            source_checkout(Some(package.clone()), &isolated).unwrap(),
            Some(package.canonicalize().unwrap())
        );
    }
}
