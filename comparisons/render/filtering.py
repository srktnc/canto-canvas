"""Compare explicit glTF mip filtering to the old single-level renderer."""
import csv
import math
import os
from pathlib import Path
from statistics import median
import subprocess
import tempfile
import sys

root = Path(__file__).resolve().parents[2]
versions = tuple(sys.argv[1:]) or ("baselevel", "pyramid")
if len(versions)!=2: raise SystemExit("pass two executable prefixes")

def run(version, prefix=None):
    env = dict(os.environ, VIEW_SWATCHES="filtering")
    env.pop("VIEW_CAPTURE", None)
    if prefix:
        env["VIEW_CAPTURE"] = str(prefix)
    output = subprocess.check_output(
        [root/f"target/sprint/{version}-view", "viewport_frames", "--ignored", "--nocapture"],
        cwd=root/"integrations/glfw", env=env, timeout=45, text=True,
    )
    rows = list(csv.reader(output.splitlines()))
    frames = [r[1:] for r in rows if r and r[0] == "frames"]
    setup, = [float(r[1]) for r in rows if r and r[0] == "setup"]
    if [r[0] for r in frames] != ["false", "true"] or not 0 < setup < math.inf:
        raise ValueError(output)
    for _, cpu, total, tail in frames:
        if not 0 < float(cpu) <= float(total) <= float(tail) < math.inf:
            raise ValueError(frames)
    return [[setup, *r] for r in frames]

with tempfile.TemporaryDirectory() as tmp:
    for version in versions:
        run(version, Path(tmp)/version)
    for orbit in ("false", "true"):
        a,b = [(Path(tmp)/f"{v}-{orbit}.rgba").read_bytes() for v in versions]
        if len(a)!=960*540*4 or len(a)!=len(b):
            raise ValueError("bad capture")
        # Interior samples avoid the projected edges and frame background.
        for left in (350, 525):
            offsets = [(y*960+x)*4 for y in range(225,300) for x in range(left,left+75)]
            if min(max(b[p:p+3]) for p in offsets)<30:
                raise ValueError("sample outside panel")
            changed = sum(a[p:p+4]!=b[p:p+4] for p in offsets)
            max_delta=max(abs(a[p+c]-b[p+c]) for p in offsets for c in range(4))
            if (left==350 and changed) or (left==525 and
                (changed<len(offsets)//2 if versions[0]=="baselevel" else max_delta>4)):
                raise ValueError((orbit,left,changed))
            print("orbit",orbit,"x",left,"changed",changed,"max delta",max_delta)

results=[]
for i in range(8):
    for version in versions if i%2==0 else versions[::-1]:
        results.extend([i+1,version,*r] for r in run(version))
name="filtering" if len(sys.argv)==1 else versions[1]+"-filtering"
with Path(__file__).with_name(name+".csv").open("w") as dst:
    out=csv.writer(dst,lineterminator="\n")
    out.writerow(["round","version","setup_us","orbit","cpu_p50_us","total_p50_us","total_p95_us"])
    out.writerows(results)
for orbit in ("false","true"):
    for version in versions:
        print(orbit,version,*(round(median(float(r[k]) for r in results
            if r[1]==version and r[3]==orbit),2) for k in (2,4,5,6)))
