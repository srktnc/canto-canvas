"""Print direct local Cargo edges and fail if a library depends on an app."""
import json
import subprocess
from pathlib import Path

root = Path(__file__).resolve().parents[1]
meta = json.loads(subprocess.check_output(
    ["cargo","metadata","--locked","--no-deps","--format-version","1"], cwd=root
))
members = {p["name"]:p for p in meta["packages"]}
graph = {}
for name, package in members.items():
    direct = set()
    for dep in package["dependencies"]:
        if dep["kind"] == "dev" or not dep.get("path"):
            continue
        target = dep["name"]
        if target not in members:
            raise SystemExit(f"{name} depends on a non-member path {target}")
        if package["publish"] != [] and members[target]["publish"] == []:
            raise SystemExit(f"public package {name} requires private {target}")
        if name != "canto-canvas" and package["publish"] != [] and target == "canto-canvas":
            raise SystemExit(f"{name} depends on the application facade")
        if "/foundation/" in Path(package["manifest_path"]).as_posix() and "/foundation/" not in Path(members[target]["manifest_path"]).as_posix():
            raise SystemExit(f"foundation package {name} depends on {target}")
        direct.add(target)
    graph[name] = sorted(direct)

def level(name, path=()):
    if name in path:
        raise SystemExit("cycle " + " -> ".join((*path,name)))
    return 1 + max((level(d,(*path,name)) for d in graph[name]),default=-1)

print("| Layer | Package | Directory | Direct workspace dependencies |")
print("| ---: | --- | --- | --- |")
for name in sorted(graph,key=lambda n:(level(n),n)):
    location = Path(members[name]["manifest_path"]).parent.relative_to(root)
    deps = ", ".join(graph[name]) or "—"
    print(f"| {level(name)} | `{name}` | `{location}` | {deps} |")
