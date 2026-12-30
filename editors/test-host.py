"""Run a real Code or Cursor extension host with isolated user data and no user extensions."""
import json
from pathlib import Path
import shutil
import subprocess
import sys
import tempfile

root = Path(__file__).resolve().parents[1]
host, cli = [Path(arg).resolve(strict=True) for arg in sys.argv[1:]]
with tempfile.TemporaryDirectory(prefix="canto-host-") as name:
    temp = Path(name)
    profile, project, ext = temp / "profile", temp / "fixture", temp / "extension"
    (profile / "User").mkdir(parents=True)
    (profile / "User/settings.json").write_text(json.dumps({
        "canto.executable": str(cli), "telemetry.telemetryLevel": "off",
        "workbench.startupEditor": "none", "extensions.autoUpdate": False,
    }))
    project.mkdir()
    (project / "app.ui").write_text("<Window><Button id='save'>Save</Button></Window>")
    (project / "style.css").write_text("#save { width:180px; height:40px }")
    shutil.copytree(root / "editors/vscode", ext, ignore=shutil.ignore_patterns("node_modules"))
    shutil.copyfile(root / "editors/host-test.cjs", ext / "host-test.cjs")
    subprocess.run(["npm", "ci", "--ignore-scripts", "--no-audit", "--no-fund",
                    "--cache", root / "target/editor-build/npm"], cwd=ext, check=True, timeout=60)
    subprocess.run([host, "--user-data-dir", profile, "--extensions-dir", temp / "plugins",
                    "--disable-workspace-trust", "--skip-welcome", "--skip-release-notes",
                    "--disable-updates", "--disable-telemetry",
                    f"--extensionDevelopmentPath={ext}", f"--extensionTestsPath={ext / 'host-test.cjs'}",
                    project], check=True, timeout=75)
    print(host.name, (project / "passed").read_text(), "activation, definitions, tree and preview passed")
