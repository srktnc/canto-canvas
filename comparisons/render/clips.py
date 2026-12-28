"""Time CPU clip changes in a prebuilt release integration test."""
import csv
import math
import os
from pathlib import Path
from statistics import median
import subprocess
import sys

root = Path(__file__).resolve().parents[2]
version = sys.argv[1]
rows = []
for run in range(8):
    env = os.environ.copy()
    env.pop("CLIP_REVERSE", None)
    if run % 2:
        env["CLIP_REVERSE"] = "1"
    output = subprocess.check_output(
        [root / f"target/sprint/{version}-view","clip_cost","--ignored","--nocapture"],
        cwd=root/"integrations/glfw",env=env,timeout=30,text=True)
    samples = [r[1:] for r in csv.reader(output.splitlines()) if r and r[0]=="clip"]
    order = ["0","0.35"]
    if [s[0] for s in samples] != (order[::-1] if run % 2 else order):
        raise ValueError(output)
    for duration,low,high in samples:
        if not 0 < float(low) <= float(high) < math.inf:
            raise ValueError(samples)
        rows.append([run+1,duration,low,high])
with Path(__file__).with_name(version+"-clips.csv").open("w") as out:
    w = csv.writer(out,lineterminator="\n")
    w.writerow(["round","duration_s","batch_p50_ns_per_frame","batch_p95_ns_per_frame"])
    w.writerows(rows)
for duration in order:
    print(duration,*(median(float(r[i]) for r in rows if r[1]==duration) for i in (2,3)))
