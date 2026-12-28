"""Run warmed panels in alternating process order and compare all captures."""
import csv
import math
from pathlib import Path
from statistics import median
import subprocess
import sys
import tempfile

baseline, candidate = sys.argv[1:]
versions = (baseline, candidate)
cases = (("static",1),("static",4),("static",8),("translate",8),("patch",8),("static",12))

def run(version, prefix=None):
    args = [f"target/sprint/{version}-panels"]
    if prefix is not None:
        args.append(prefix)
    output = subprocess.check_output(args, text=True, stderr=subprocess.DEVNULL, timeout=45)
    rows = list(csv.DictReader(output.splitlines()))
    if [(r["case"],int(r["panels"])) for r in rows] != list(cases):
        raise ValueError(output)
    for r in rows:
        cpu, p50, p95 = (float(r[k]) for k in ("cpu_p50_us","total_p50_us","total_p95_us"))
        n = int(r["panels"])
        retained = n <= 8 or version in ("expanded","expanded-final")
        changed = n if r["case"] == "patch" else 0
        expected = (n,1 if retained and version!="separate" else n,
                    n*100-changed if retained else 0,changed*8 if retained else n*7200)
        if (not 0 < cpu <= p50 <= p95 < math.inf or
                tuple(int(r[k]) for k in ("draws","submits","reused","bytes"))!=expected):
            raise ValueError(r)
    return rows

with tempfile.TemporaryDirectory() as folder:
    for version in versions:
        run(version, str(Path(folder)/version))
    for case,n in cases:
        for i in (0,7,19):
            a,b = [(Path(folder)/f"{v}-{case}-{n}-{i}.rgba").read_bytes() for v in versions]
            if a!=b or len(a)!=1280*800*4 or a[:4]!=bytes([0,0,0,255]):
                raise ValueError((case,n,i))
            for panel in range(n):
                start=4*(1280*(60*panel+12)+121)
                if a[start:start+4] != bytes.fromhex("33ccaaff" if panel%2 else "ca5544ff"):
                    raise ValueError((case,n,i,panel))

results = []
for i in range(8):
    for version in versions if i%2 == 0 else versions[::-1]:
        results.extend(dict(round=i+1,version=version,**r) for r in run(version))
with Path(__file__).with_name(candidate+"-panels.csv").open("w") as file:
    out=csv.DictWriter(file, fieldnames=results[0], lineterminator="\n")
    out.writeheader()
    out.writerows(results)
for case,n in cases:
    for version in versions:
        print(case,n,version,*(round(median(float(r[key]) for r in results
            if r["version"]==version and r["case"]==case and int(r["panels"])==n),2)
            for key in ("cpu_p50_us","total_p50_us","total_p95_us")))
