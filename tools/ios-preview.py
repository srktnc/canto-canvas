"""Wrap the Orbit simulator executable in an ad-hoc signed app bundle."""
from pathlib import Path
import os
import plistlib
import shutil
import subprocess
import argparse

root = Path(__file__).resolve().parents[1]
target = Path(os.environ.get("CARGO_TARGET_DIR", root / "target"))
parser = argparse.ArgumentParser()
parser.add_argument("--device", action="store_true", help="build an ad-hoc device bundle for local inspection")
device = parser.parse_args().device
triple = "aarch64-apple-ios" if device else "aarch64-apple-ios-sim"
binary = target / triple / "debug/examples/portable"
if not binary.is_file():
    raise SystemExit(f"Build --example portable --target {triple} first")
app = target / ("mobile/device/Orbit.app" if device else "mobile/Orbit.app")
app.mkdir(exist_ok=True, parents=True)
shutil.copy2(binary, app / "Orbit")
info = {
    "CFBundleIdentifier": "dev.canto.orbit",
    "CFBundleExecutable": "Orbit",
    "CFBundleName": "Orbit",
    "CFBundlePackageType": "APPL",
    "CFBundleShortVersionString": "0.1.0",
    "CFBundleVersion": "1",
    "CFBundleSupportedPlatforms": ["iPhoneOS" if device else "iPhoneSimulator"],
    "UIDeviceFamily": [1, 2],
    "UILaunchScreen": {},
}
(app / "Info.plist").write_bytes(plistlib.dumps(info))
subprocess.run(["codesign", "--force", "--sign", "-", str(app)], check=True)
subprocess.run(["codesign", "--verify", "--strict", str(app)], check=True)
print(app)
