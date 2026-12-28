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
target = Path(os.environ.get("CARGO_TARGET_DIR", "target")).resolve()
packages = target / "package"
meta = json.loads(subprocess.check_output(["cargo","metadata","--locked","--format-version","1","--no-deps"]))
records = {}
for item in meta["packages"]:
    name, version = item["name"], item["version"]
    prefix = f"{name}-{version}"
    path = packages / (prefix + ".crate")
    required = ["Cargo.toml","src/lib.rs","LICENSE-MIT","LICENSE-APACHE"]
    if name == "canto-canvas":
        required.extend(["llms.txt","docs/ui-language.md","src/bin/canto/properties.txt",
                         "recipes/mixer/view.ui","fonts/inter.txt","fonts/dmserifdisplay.txt"])
    if name == "canto-render":
        required.append("src/boxes.wgsl")
    with tarfile.open(path, "r:gz") as archive:
        for file in required:
            data = archive.extractfile(prefix + "/" + file).read()
            if not data or data != (packages / prefix / file).read_bytes():
                raise SystemExit(f"invalid packaged {name}/{file}")
            if file.startswith("LICENSE-") and data != (root/file).read_bytes():
                raise SystemExit(f"license mismatch in {name}")
        revision = json.load(archive.extractfile(prefix + "/.cargo_vcs_info.json"))["git"]["sha1"]
        if revision != subprocess.check_output(["git","rev-parse","HEAD"],text=True).strip():
            raise SystemExit(f"stale package {name}, rerun cargo package --workspace --locked --all-features")
    records[name] = dict(version=version, archive=path.name, sha256=hashlib.sha256(path.read_bytes()).hexdigest(), revision=revision)
if set(records) != {"canto-canvas","canto-core","canto-render"}:
    raise SystemExit("unexpected workspace members")

with tempfile.TemporaryDirectory(dir=target) as tmp:
    consumer = Path(tmp)
    (consumer/"src").mkdir()
    patches = []
    dependencies = []
    for name, row in sorted(records.items()):
        package = packages / f"{name}-{row['version']}"
        patches.append(f'{name} = {{ path = {json.dumps(str(package))} }}')
        dependencies.append(f'{name} = "={row["version"]}"')
    lines = ['[workspace]', '[package]', 'name="canto-consumer"', 'edition="2024"', 'version="0.0.0"',
             '[profile.dev]','debug=0','[dependencies]','serde_json="1"', *dependencies, '[patch.crates-io]', *patches]
    (consumer/"Cargo.toml").write_text("\n".join(lines)+"\n")
    (consumer/"Cargo.lock").write_bytes((root/"Cargo.lock").read_bytes())
    (consumer/"src/main.rs").write_text('''
use canto_canvas::compiler::{Program,recipes::recipe};
fn main()->Result<(),String>{
    let demo=recipe("mixer").unwrap();
    let program=Program::parse(demo["ui"].as_str().unwrap(),demo["css"].as_str().unwrap())?;
    let mut model=demo["props"].clone();
    let mut ui=program.render(&model,None)?;
    ui.try_layout(440.,480.)?;
    ui.drive(&demo["steps"],Some((&program,&mut model)))?;
    assert_eq!(model["gain"],0.75);
    assert_eq!(canto_core::Rect::new(0.,0.,20.,30.).center(),(10.,15.));
    assert!(canto_render::Boxes::default().is_empty());
    Ok(())
}
''')
    subprocess.run(["cargo","run","--quiet","--offline","--target-dir",target],cwd=consumer,check=True)
    subprocess.run(["cargo","check","--quiet","--locked","--offline","--target-dir",target],cwd=consumer,check=True)
report = packages / "verified.json"
report.write_text(json.dumps(records,indent=2,sort_keys=True)+"\n")
print(report)
