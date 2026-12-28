"""Build and present one input-tested frame on each native host."""
import os
from pathlib import Path
import subprocess

root = Path(__file__).resolve().parents[1]
target = root / "target" / "integrations"
for host in ["sdl3", "glfw", "bevy"]:
    manifest = root / "integrations" / host / "Cargo.toml"
    subprocess.run(["cargo", "build", "--locked", "--manifest-path", manifest,
                    "--target-dir", target], cwd=root, check=True)
    name = "canto-" + host + (".exe" if os.name == "nt" else "")
    subprocess.run([target / "debug" / name], cwd=root, timeout=35, check=True,
                   env={**os.environ, "CANTO_SMOKE": "1"})
    print(host, "frame passed", flush=True)
