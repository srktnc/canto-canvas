"""Compare prebuilt GLFW integration test binaries in the fixture directory."""
from pathlib import Path
import csv
import math
import os
from statistics import median
import subprocess
import tempfile
import sys

root=Path(__file__).resolve().parents[2]
experiment=sys.argv[1] if len(sys.argv)>1 else "viewport"
versions={"morph-packed":("morphed","packed"),"morph-index":("morphed","indexed"),"bloom":("unmorphed","morphed"),"morph-control":("unmorphed","morphed"),"steady-joints":("fade","steady"),"transition":("cut","fade"),"continuous":("cut","fade"),"rig":("rigid","skinned"),"playback":("paused","playing"),"skip-missing":("pbr","pbrfast"),"finishes":("flat","pbr"),"swatch-control":("flat","pbr"),"alpha":("solid","alpha"),"opaque":("solid","alpha"),"viewport":("baked","nodes"),"fallback":("nodes","materials"),"swatches":("plain","textured")}[experiment]
def run(version,capture=None):
    env=os.environ.copy()
    env.pop("VIEW_SWATCHES",None)
    if experiment in ("bloom","morph-index","morph-packed"):
        env["VIEW_SWATCHES"]="bloom"
    if experiment=="morph-control":
        env["VIEW_SWATCHES"]="playing"
    if experiment in ("transition","continuous","steady-joints"):
        env["VIEW_SWATCHES"]="transition" if experiment!="continuous" else "playing"
    if experiment=="rig":
        env["VIEW_SWATCHES"]="reed"
    if experiment=="playback":
        env["VIEW_SWATCHES"]="reed" if version=="paused" else "playing"
        version="skinned"
    if experiment in ("finishes","skip-missing"):
        env["VIEW_SWATCHES"]="finishes"
    if experiment=="alpha":
        env["VIEW_SWATCHES"]="alpha"
    if experiment in ("opaque","swatch-control"):
        env["VIEW_SWATCHES"]="textured"
    if experiment=="swatches":
        env["VIEW_SWATCHES"]=version
        version="materials"
    env.pop("VIEW_CAPTURE",None)
    if capture:
        env["VIEW_CAPTURE"]=str(capture)
    output=subprocess.check_output([root/f"target/sprint/{version}-view","viewport_frames",
        "--ignored","--nocapture"],cwd=root/"integrations/glfw",env=env,timeout=30,text=True)
    rows=[r[1:] for r in csv.reader(output.splitlines()) if r and r[0]=="frames"]
    if [r[0] for r in rows]!=["false","true"]:
        raise ValueError(output)
    for _,cpu,total,tail in rows:
        if not 0<float(cpu)<=float(total)<=float(tail)<math.inf:
            raise ValueError(rows)
    return rows

with tempfile.TemporaryDirectory() as folder:
    for version in versions:
        run(version,Path(folder)/version)
    for orbit in ("false","true"):
        a,b=[(Path(folder)/f"{version}-{orbit}.rgba").read_bytes() for version in versions]
        if (len(a)!=960*540*4 or len(b)!=len(a) or (a==b)!=(experiment not in ("swatches","alpha","finishes","playback","transition","bloom"))
                or max(a[::4])==0 or max(b[::4])==0):
            raise ValueError((orbit,sum(x!=y for x,y in zip(a,b))))

results=[]
for i in range(8):
    for version in versions if i%2==0 else versions[::-1]:
        results.extend([i+1,version,*r] for r in run(version))
with Path(__file__).with_name(experiment+".csv").open("w") as dst:
    out=csv.writer(dst,lineterminator="\n")
    out.writerow(["round","version","orbit","cpu_p50_us","total_p50_us","total_p95_us"])
    out.writerows(results)
for orbit in ("false","true"):
    for version in versions:
        print(orbit,version,*(round(median(float(r[k]) for r in results
            if r[1]==version and r[2]==orbit),2) for k in (3,4,5)))
