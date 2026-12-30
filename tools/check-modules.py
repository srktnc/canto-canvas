"""Check normal dependency boundaries without dev-dependency feature unification."""
from pathlib import Path
import subprocess

root = Path(__file__).resolve().parents[1]
cases = {
    "": ({"canto-core"}, {"canto-ui", "wgpu", "winit", "canto-editor"}),
    "docking": ({"canto-docking"}, {"canto-ui", "wgpu", "winit"}),
    "render": ({"canto-render", "wgpu"}, {"canto-ui", "winit"}),
    "ui,shadcn,docking": ({"canto-ui", "canto-shadcn", "canto-docking"},
                           {"canto-controls", "canto-editor-view", "canto-syntax"}),
    "editor": ({"canto-editor-view"}, {"canto-controls", "tree-sitter"}),
    "widgets": ({"canto-controls"}, {"canto-shadcn", "tree-sitter"}),
}
for features, (required, forbidden) in cases.items():
    options = ["-p", "canto-canvas", "--locked", "--no-default-features"]
    if features:
        options.extend(["--features", features])
    tree = subprocess.check_output(
        ["cargo", "tree", *options, "--edges", "normal", "--prefix", "none", "--format", "{p}"],
        cwd=root, text=True)
    packages = {line.split()[0] for line in tree.splitlines() if line.strip()}
    if required - packages or forbidden & packages:
        raise SystemExit(f"{features} missing {required - packages}, unexpected {forbidden & packages}")
    subprocess.run(["cargo", "check", "--lib", *options], cwd=root, check=True)
    print(features or "core", len(packages), "normal dependency names including the facade", flush=True)
