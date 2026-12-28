"""Compare pointer down, move and release on multilingual labels."""
import csv
from pathlib import Path
from statistics import median
import subprocess
import sys

versions=sys.argv[1:]
if len(versions)!=2:
    raise SystemExit("pass two binary prefixes")

def run(version, *args):
    return subprocess.check_output([f"target/sprint/{version}-selection",*args],
                                   timeout=30,text=True).splitlines()

a,b=[run(v,"--verify") for v in versions]
if len(a)!=5501 or a!=b:
    raise ValueError("selection results differ or are missing")
results=[]
cases=("latin","bidi","emoji","ellipsis","uppercase")
for i in range(8):
    for version in versions if i%2==0 else versions[::-1]:
        rows=list(csv.DictReader(run(version)))
        if tuple(r["case"] for r in rows)!=cases:
            raise ValueError(rows)
        results.extend(dict(round=i+1,version=version,**r) for r in rows)
with Path(__file__).with_name(versions[1]+"-selection.csv").open("w") as f:
    out=csv.DictWriter(f,fieldnames=results[0],lineterminator="\n")
    out.writeheader()
    out.writerows(results)
for case in cases:
    for version in versions:
        print(case,version,*(round(median(float(r[key]) for r in results
            if r["version"]==version and r["case"]==case),3) for key in ("p50_us","p95_us")))
