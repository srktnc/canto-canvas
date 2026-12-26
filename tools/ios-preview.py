"""Wrap the Orbit simulator executable in an ad-hoc signed app bundle."""
from pathlib import Path
import os
import plistlib
import shutil
import subprocess

root = Path(__file__).resolve().parents[1]
target = Path(os.environ.get("CARGO_TARGET_DIR", root / "target"))
binary = target / "aarch64-apple-ios-sim/debug/examples/portable"
if not binary.is_file():
    raise SystemExit("Build --example portable --target aarch64-apple-ios-sim first")
app = target / "mobile/Orbit.app"
app.mkdir(exist_ok=True, parents=True)
shutil.copy2(binary, app / "Orbit")
info = {
    "CFBundleIdentifier": "dev.canto.orbit",
    "CFBundleExecutable": "Orbit",
    "CFBundleName": "Orbit",
    "CFBundlePackageType": "APPL",
    "CFBundleShortVersionString": "0.1.0",
    "CFBundleVersion": "1",
    "CFBundleSupportedPlatforms": ["iPhoneSimulator"],
    "UIDeviceFamily": [1, 2],
    "UILaunchScreen": {},
}
(app / "Info.plist").write_bytes(plistlib.dumps(info))
subprocess.run(["codesign", "--force", "--sign", "-", str(app)], check=True)
subprocess.run(["codesign", "--verify", "--strict", str(app)], check=True)
print(app)
