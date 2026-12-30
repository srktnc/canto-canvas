"""Verify packaged source and compile a consumer against the extracted archives."""
import hashlib
import json
import os
from pathlib import Path
import subprocess
import tarfile
import tempfile

root = Path(__file__).resolve().parents[1]
os.chdir(root)
meta = json.loads(subprocess.check_output(["cargo","metadata","--locked","--format-version","1","--no-deps"]))
target = Path(meta["target_directory"])
packages = target / "package"
assets = {
    "canto-canvas": ["llms.txt", "docs/ui-language.md", "recipes/mixer/view.ui", "tests/chromium_geometry.json"],
    "canto-shadcn": ["src/components.css", "src/application.css", "src/theme.css", "src/licenses/shadcn-MIT.txt"],
    "canto-ui": ["src/design/mesh.wgsl", "src/ui.rs"],
    "canto-rjx": ["Welcome.rjx", "Counter.rjx", "Inbox.rjx", "src/expr.rs", "src/view.rs"],
    "canto-compiler": ["src/properties.txt"],
    "canto-paint": ["src/glyphs.wgsl", "fonts/inter.txt", "fonts/inter.ttf", "fonts/dmserifdisplay.txt",
                    "fonts/dmserifdisplay.ttf"],
    "canto-render": ["src/boxes.wgsl", "src/indirect.wgsl", "src/cull.wgsl"],
    "canto-shader": [f"src/{name}.wgsl" for name in ("plane", "plane_map", "tracks", "css-motion", "mesh", "liquid")],
}
# Cargo reports publish = false as an empty registry list. Binary-only tools
# are tested from the checkout and must not be dependencies of the consumer.
publishable = [item for item in meta["packages"] if item["publish"] != []]
missing = (set(assets) | {"canto-core"}) - {item["name"] for item in publishable}
if missing:
    raise SystemExit(f"missing release packages: {sorted(missing)}")
head = subprocess.check_output(["git", "rev-parse", "HEAD"], text=True).strip()
records = {}
for item in publishable:
    name, version = item["name"], item["version"]
    prefix = f"{name}-{version}"
    path = packages / (prefix + ".crate")
    required = ["Cargo.toml","src/lib.rs","LICENSE-MIT","LICENSE-APACHE"]
    required.extend(assets.get(name, []))
    # Check every packaged shader, font and license against its source.
    source = Path(item["manifest_path"]).parent
    with tarfile.open(path, "r:gz") as archive:
        for file in required:
            data = archive.extractfile(prefix + "/" + file).read()
            if not data or data != (packages / prefix / file).read_bytes():
                raise SystemExit(f"invalid packaged {name}/{file}")
            if file != "Cargo.toml" and data != (source / file).read_bytes():
                raise SystemExit(f"stale packaged file {name}/{file}")
            if file.startswith("LICENSE-") and data != (root/file).read_bytes():
                raise SystemExit(f"license mismatch in {name}")
        vcs = json.load(archive.extractfile(prefix + "/.cargo_vcs_info.json"))["git"]
        if vcs.get("dirty"):
            raise SystemExit(f"dirty source in {name}")
        revision = vcs["sha1"]
        if revision != head:
            raise SystemExit(f"stale package {name}, rerun the workspace packaging step in docs/release.md")
    records[name] = dict(version=version, archive=path.name, sha256=hashlib.sha256(path.read_bytes()).hexdigest(), revision=revision)

with tempfile.TemporaryDirectory(dir=target) as tmp:
    consumer = Path(tmp)
    (consumer/"src").mkdir()
    patches = []
    dependencies = []
    for name, row in sorted(records.items()):
        package = packages / f"{name}-{row['version']}"
        patches.append(f'{name} = {{ path = {json.dumps(str(package))} }}')
        if name == "canto-canvas":
            dependencies.append(f'{name} = "={row["version"]}"')
    lines = ['[workspace]', '[package]', 'name="canto-consumer"', 'edition="2024"', 'version="0.0.0"',
             '[profile.dev]','debug=0','[dependencies]','serde_json="1"', *dependencies, '[patch.crates-io]', *patches]
    (consumer/"Cargo.toml").write_text("\n".join(lines)+"\n")
    (consumer/"Cargo.lock").write_bytes((root/"Cargo.lock").read_bytes())
    counter = packages / ("canto-rjx-"+records["canto-rjx"]["version"]) / "Counter.rjx"
    (consumer/"Counter.rjx").write_bytes(counter.read_bytes())
    (consumer/"Inbox.rjx").write_bytes(counter.with_name("Inbox.rjx").read_bytes())
    (consumer/"src/main.rs").write_text('''
use canto_canvas::compiler::{Program,recipes::recipe};
fn main()->Result<(),String>{
    let component = canto_canvas::compiler::compile_rjx(include_str!("../Counter.rjx"))?;
    assert!(component.rust.contains("pub fn dispatch"));
    let inbox = canto_canvas::compiler::compile_rjx(include_str!("../Inbox.rjx"))?;
    assert!(inbox.rust.contains("pub messages: Vec<Message>"));
    let style = canto_canvas::shadcn::DARK.application("Button{height:30px}");
    let mut view = canto_canvas::ui::Ui::parse("<Window><Button id='b'>Submit</Button></Window>", &style)?;
    view.try_layout(280.,200.)?;
    assert_eq!(view.get("b").unwrap().bounds.h,30.);
    let demo=recipe("mixer").unwrap();
    let program=Program::parse(demo["ui"].as_str().unwrap(),demo["css"].as_str().unwrap())?;
    let mut model=demo["props"].clone();
    let mut ui=program.render(&model,None)?;
    ui.try_layout(440.,480.)?;
    ui.drive(&demo["steps"],Some((&program,&mut model)))?;
    assert_eq!(model["gain"],0.75);
    assert_eq!(canto_canvas::Rect::new(0.,0.,20.,30.).center(),(10.,15.));
    assert!(canto_canvas::render::Boxes::default().is_empty());
    let mut editor=canto_canvas::editor::Editor::new("Document",true);
    editor.scroll_to_y(24.);
    let sample=canto_canvas::inspector::FrameSample::default();
    assert!(sample.gpu_pass_ms.is_none());
    Ok(())
}
''')
    subprocess.run(["cargo","run","--quiet","--offline","--target-dir",target],cwd=consumer,check=True)
    subprocess.run(["cargo","check","--quiet","--locked","--offline","--target-dir",target],cwd=consumer,check=True)
report = packages / "verified.json"
report.write_text(json.dumps(records,indent=2,sort_keys=True)+"\n")
print(report)
