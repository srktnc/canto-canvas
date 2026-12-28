"""Compare wall time and encoded size and decode all frames outside timing."""
import csv
import os
from pathlib import Path
from statistics import median
import subprocess
import tempfile
from time import perf_counter
from PIL import Image

root = Path(__file__).resolve().parents[2]
os.chdir(root)
binaries = ("full", "delta")
results = []
with tempfile.TemporaryDirectory() as folder:
    for case, count, fps in [("animate",60,30),("3d",96,24)]:
        for i in range(6):
            outputs = {}
            for version in binaries if i%2==0 else binaries[::-1]:
                out = Path(folder)/f"{version}-{i}-{case}.png"
                outputs[version] = out
                args = (["animate","examples/export/view.ui","examples/export/view.css",out,
                         "--props","examples/export/view.props.json","--frames",str(count)]
                        if case=="animate" else
                        ["--export","integrations/glfw/bloom.glb",out,"--clip","1"])
                command=[f"target/sprint/{version}-{case}",*args,"--fps",str(fps),"--size","640x360"]
                start=perf_counter()
                subprocess.run(command,check=True,timeout=90,stdout=subprocess.DEVNULL)
                elapsed=(perf_counter()-start)*1000
                results.append([case,i+1,version,count,fps,out.stat().st_size,round(elapsed,3)])
            with Image.open(outputs["full"]) as a, Image.open(outputs["delta"]) as b:
                if a.n_frames!=count or b.n_frames!=count or a.size!=b.size or b.size!=(640,360):
                    raise ValueError("frame count or size")
                first=a.convert("RGBA").tobytes()
                changed=False
                for frame in range(count):
                    a.seek(frame)
                    b.seek(frame)
                    for image in (a,b):
                        if abs(image.info["duration"]-1000/fps)>1e-5 or image.info["loop"]!=0:
                            raise ValueError("timing mismatch")
                    expected=a.convert("RGBA").tobytes()
                    if expected!=b.convert("RGBA").tobytes():
                        raise ValueError((case,i,frame))
                    changed |= expected!=first
                if not changed:
                    raise ValueError("static output")
        for version in binaries:
            rows=[r for r in results if r[0]==case and r[2]==version]
            print(case,version,median(r[5] for r in rows),median(r[6] for r in rows),flush=True)
with Path(__file__).with_suffix(".csv").open("w") as file:
    writer=csv.writer(file,lineterminator="\n")
    writer.writerow(["case","round","version","frames","fps","bytes","wall_ms"])
    writer.writerows(results)
