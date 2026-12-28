"""Compare fresh processes. The first inspect includes any lazy construction."""
import csv
import math
from pathlib import Path
from statistics import median
import subprocess
import sys

args = ["--paint"] if "--paint" in sys.argv else []
versions=[arg for arg in sys.argv[1:] if arg!="--paint"]
if len(versions)!=2:
    raise SystemExit("pass two binary prefixes")
cases=[(str(n),case) for n in (32,1000,10000,100000) for case in ("inspect","click","miss")]
results=[]
for i in range(6):
    for version in versions if i%2==0 else versions[::-1]:
        output=subprocess.check_output([f"target/sprint/{version}-pick",*args],timeout=45,text=True)
        rows=list(csv.DictReader(output.splitlines()))
        if [(r["count"],r["case"]) for r in rows]!=cases:
            raise ValueError(rows)
        for r in rows:
            if not 0<=float(r["p50_us"])<=float(r["p95_us"])<math.inf:
                raise ValueError(r)
        results.extend(dict(round=i+1,version=version,**r) for r in rows)
with Path(__file__).with_name(versions[1]+("-paint" if args else "")+"-picking.csv").open("w") as dst:
    out=csv.DictWriter(dst,fieldnames=results[0],lineterminator="\n")
    out.writeheader()
    out.writerows(results)
for count,case in cases:
    print(count,case,*(round(median(float(r[key]) for r in results
        if r["version"]==v and r["count"]==count and r["case"]==case),4)
        for v in versions for key in ("first_us","p50_us","p95_us")))
