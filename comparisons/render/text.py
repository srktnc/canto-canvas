"""Compare two release text sweeps, including all pixels before timing."""
import csv
import math
from pathlib import Path
from statistics import median
import subprocess
import sys
import tempfile

versions = sys.argv[1:]
if len(versions)!=2:
    raise SystemExit("pass baseline and candidate prefixes")
cases = ("ascii", "ellipsis", "mixed", "wrapped", "editing")
def run(version, prefix=None):
    args = [f"target/sprint/{version}-text"]
    if prefix:
        args.append(prefix)
    output = subprocess.check_output(args,text=True,timeout=45,stderr=subprocess.DEVNULL)
    rows = list(csv.DictReader(output.splitlines()))
    if tuple(row["case"] for row in rows)!=cases:
        raise ValueError(output)
    for r in rows:
        cpu, p50, p95 = (float(r[k]) for k in ("cpu_p50_us","total_p50_us","total_p95_us"))
        if not 0 < cpu <= p50 <= p95 < math.inf or int(r["labels"])!=160:
            raise ValueError(r)
    return rows

with tempfile.TemporaryDirectory() as tmp:
    for version in versions:
        run(version,str(Path(tmp)/version))
    for case in cases:
        first = None
        for i in (0,19):
            a,b = [(Path(tmp)/f"{version}-{case}-{i}.rgba").read_bytes() for version in versions]
            if len(a)!=1280*800*4 or a!=b or max(a[::4])==0:
                raise ValueError((case,i))
            if first is not None and (a!=first)!=(case=="editing"):
                raise ValueError(("unexpected frame change",case))
            first = a

results = []
for i in range(6):
    for version in versions if i%2==0 else versions[::-1]:
        results.extend(dict(round=i+1,version=version,**r) for r in run(version))
with Path(__file__).with_name(versions[1]+"-text.csv").open("w") as f:
    out=csv.DictWriter(f,fieldnames=results[0],lineterminator="\n")
    out.writeheader()
    out.writerows(results)
for case in cases:
    for version in versions:
        print(case,version,*(round(median(float(r[key]) for r in results
            if r["version"]==version and r["case"]==case),2)
            for key in ("cpu_p50_us","total_p50_us","total_p95_us")))
