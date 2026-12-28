"""Time end-to-end RGBA readback. Keep this separate from fenced-only runs."""
from pathlib import Path
import subprocess,os
root=Path(__file__).resolve().parents[2]
os.chdir(root)
app="target/sprint/flutter_run/build/macos/Build/Products/Release/canto_flutter_probe.app/Contents/MacOS/canto_flutter_probe"
for i in (1,2,3):
    for name in (["flutter","copy"] if i%2 else ["copy","flutter"]):
        exe=app if name=="flutter" else "target/release/canto-egui-comparison"
        result=subprocess.run([exe],env={**os.environ,"CANTO_READBACK":"1"},capture_output=True,text=True,timeout=35)
        lines=[row for row in result.stdout.splitlines() if row.startswith(("100,","1000,"))]
        if result.returncode or len(lines)!=6:
            raise ValueError((name,result.returncode,result.stdout[:500],result.stderr[:700]))
        Path(f"comparisons/lead/{name}-{i}.csv").write_text("\n".join(lines)+"\n")
        print(i,name,lines[-1],flush=True)
