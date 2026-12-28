"""Validate scrolled pixels before comparing two prebuilt release examples."""
import csv
import math
from pathlib import Path
from statistics import median
import subprocess
import sys
import tempfile

versions=sys.argv[1:]
if len(versions)!=2:
    raise SystemExit("pass two binary prefixes")
cases=[("boxes",100),("boxes",1000),("boxes",10000),("labels",1000)]
keys=("scroll_p50_us","cpu_p50_us","total_p50_us","total_p95_us")
def run(version,prefix=None):
    args=[f"target/sprint/{version}-scroll"]
    if prefix:
        args.append(str(prefix))
    rows=list(csv.DictReader(subprocess.check_output(args,timeout=60,text=True,stderr=subprocess.DEVNULL).splitlines()))
    if [(r["case"],int(r["rows"])) for r in rows]!=cases:
        raise ValueError(rows)
    for r in rows:
        scroll,cpu,total,tail=(float(r[k]) for k in keys)
        if not 0<=scroll<=cpu<=total<=tail<math.inf:
            raise ValueError(r)
    return rows

with tempfile.TemporaryDirectory() as tmp:
    for v in versions:
        run(v,Path(tmp)/v)
    for kind,n in cases:
        for i in (0,9,69):
            a,b=[(Path(tmp)/f"{v}-{kind}-{n}-{i}.rgba").read_bytes() for v in versions]
            if len(a)!=640*480*4 or a!=b:
                raise ValueError((kind,n,i,"pixel mismatch"))
            for y in [2,127,352,402]:
                idx=(y*640+512)*4
                row=(y+(i+1)*13)//24
                expected="000000ff" if y>=360 else ("404050ff" if row%2 else "252530ff")
                if a[idx:idx+4]!=bytes.fromhex(expected):
                    raise ValueError((kind,n,i,y,a[idx:idx+4].hex(),expected))
results=[]
for i in range(6):
    for v in versions if i%2==0 else versions[::-1]:
        results.extend(dict(round=i+1,version=v,**r) for r in run(v))
with Path(__file__).with_name(versions[1]+"-scroll.csv").open("w") as f:
    out=csv.DictWriter(f,fieldnames=results[0],lineterminator="\n")
    out.writeheader()
    out.writerows(results)
for case,n in cases:
    for v in versions:
        print(case,n,v,*(round(median(float(r[k]) for r in results if r["version"]==v
            and r["case"]==case and int(r["rows"])==n),3) for k in keys))
