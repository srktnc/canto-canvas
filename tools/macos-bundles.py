"""Assemble local Apple silicon or Intel bundles for the current host."""
from pathlib import Path
import plistlib
import shutil
import subprocess
import sys

ROOT = Path(__file__).resolve().parents[1]
TARGET = ROOT / "target"
APPS = {
    "canto-canvas": "Canto Canvas",
    "canto-studio": "Canto Studio",
    "examples/visual": "Canto Color Studies",
    "examples/shader": "Canto Aurora",
    "examples/list": "Canto Color Atlas",
    "examples/gallery": "Canto Gallery",
    "examples/motion": "Canto Kinetic Bloom",
    "examples/desktop": "Canto Desktop",
    "examples/floating": "Canto Float",
    "examples/launcher": "Canto Launch",
    "examples/dashboard": "Canto Dashboard",
    "examples/player": "Canto Wave Deck",
    "examples/code": "Canto Code",
    "examples/workbench": "Canto Workbench",
    "examples/app": "Canto Journal",
    "examples/materials": "Canto Liquid Light",
    "examples/portable": "Canto Orbit",
    "examples/lab": "Canto Lab",
}


def main():
    if sys.platform != "darwin":
        raise SystemExit("Requires macOS with codesign")
    if sys.argv[1:] == ["--viewport"]:
        subprocess.run(["cargo", "build", "--locked", "--release", "--manifest-path",
                        "integrations/glfw/Cargo.toml", "--target-dir", str(TARGET)], cwd=ROOT, check=True)
        apps = {"canto-glfw": "Canto Viewport"}
    elif len(sys.argv) == 1:
        apps = APPS
        subprocess.run(["cargo", "build", "--locked", "--release", "--bins", "--examples",
                    "--features", "desktop,code,audio", "--target-dir", str(TARGET)], cwd=ROOT, check=True)
    else:
        raise SystemExit("Usage: python3 tools/macos-bundles.py [--viewport]")
    for binary, name in apps.items():
        app = TARGET / (name + ".app")
        contents = app / "Contents"
        executable = Path(binary).name
        folder = contents / "MacOS"
        folder.mkdir(exist_ok=True, parents=True)
        destination = folder / executable
        staged = folder / ("next-" + executable)
        shutil.copy2(TARGET / "release" / binary, staged)
        staged.replace(destination)
        metadata = {
            "CFBundleExecutable": executable,
            "CFBundleName": name,
            "CFBundleIdentifier": "local.canto-canvas." + executable,
            "CFBundlePackageType": "APPL",
            "CFBundleVersion": "1",
            "NSHighResolutionCapable": True,
        }
        (contents / "Info.plist").write_bytes(plistlib.dumps(metadata))
        resources = contents / "Resources"
        resources.mkdir(exist_ok=True)
        if binary == "canto-glfw":
            shutil.copy2(ROOT / "integrations/glfw/tetrahedron.gltf", resources)
        for license_path in ["LICENSE-MIT", "LICENSE-APACHE", "fonts/inter.txt", "fonts/dmserifdisplay.txt"]:
            shutil.copy2(ROOT / license_path, resources)
        subprocess.run(["codesign", "--force", "--sign", "-", str(app)], check=True)
        subprocess.run(["codesign", "--verify", "--strict", str(app)], check=True)
        print(app)


if __name__ == "__main__":
    main()
