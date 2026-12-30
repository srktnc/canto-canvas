"""Run local Metal probes. Flutter and its Canto reference include readback."""
import csv
import os
from pathlib import Path
import subprocess

root=Path(__file__).resolve().parents[2]
os.chdir(root)
target=root/"target"
env=dict(os.environ,UV_CACHE_DIR=str(target/"qt-cache"),UV_PYTHON_INSTALL_DIR=str(target/"qt-python"),QML_DISABLE_DISK_CACHE="1")
cmds=[
    ["target/release/canto-egui-comparison"],
    ["target/release/canto-gpui-bench"],
    ["target/release/canto-slint-bench"],
    ["uv","run","--offline","--no-project","--python","3.12","--with","PySide6-Essentials==6.12.1","python","comparisons/qt/bench.py"],
    ["target/sprint/flutter_run/build/macos/Build/Products/Release/canto_flutter_probe.app/Contents/MacOS/canto_flutter_probe"],
    ["target/release/canto-egui-comparison"],
]
rows=[]
for i,cmd in enumerate(cmds):
    result=subprocess.run(cmd,env=env if i<4 else dict(env,CANTO_READBACK="1"),timeout=90,text=True,capture_output=True)
    data=[r for r in csv.reader(result.stdout.splitlines()) if r and r[0] in ("100","1000")]
    if result.returncode or len(data)!=(24 if i==0 else 6):
        raise SystemExit((cmd,result.stderr[-600:],result.stdout[:300],len(data)))
    rows.extend(data)
with Path(__file__).with_name("316.csv").open("w") as f:
    out=csv.writer(f,lineterminator="\n")
    out.writerow(["count","scene","engine","p50_ms","p95_ms"])
    out.writerows(rows)
