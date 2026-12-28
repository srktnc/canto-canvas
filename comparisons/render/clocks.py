"""Check per-frame traffic and compare CPU and completion time for two builds."""
import csv
from pathlib import Path
import statistics
import subprocess
import sys

phases = "--phases" in sys.argv
if phases:
    sys.argv.remove("--phases")
versions = ("independent", sys.argv[1]) if len(sys.argv) == 2 else tuple(sys.argv[1:])
if len(versions) != 2:
    raise SystemExit("pass one candidate prefix or a baseline and candidate")
cases = ("rounded", "sparse", "moving", "opposite", "paint", "mixed")
results = []
for i in range(8):
    for version in versions if i%2 == 0 else versions[::-1]:
        output = subprocess.check_output([f"target/sprint/{version}-render","--traffic"] + (["--phases"] if phases else []),
                                          text=True, timeout=30, stderr=subprocess.DEVNULL)
        rows = list(csv.DictReader(output.splitlines()))
        if tuple(r["case"] for r in rows) != cases:
            raise ValueError(output)
        for r, expected in zip(rows, (0,16,8000,8000,64000,72000)):
            if int(r["upload_bytes"]) != expected or int(r["box_draws"]) != 1:
                raise ValueError(r)
            if phases and r["case"]=="sparse":
                if int(r["uploaded"]) != 2 or int(r["reused"]) != (998 if version == versions[1] else 0):
                    raise ValueError(r)
            results.append(dict(round=i+1, version=version, **r))

with Path(__file__).with_name(versions[1]+"-frames.csv").open("w") as dst:
    out = csv.DictWriter(dst, fieldnames=results[0], lineterminator="\n")
    out.writeheader()
    out.writerows(results)
metrics = ("cpu_p50_us","total_p50_us","total_p95_us")
if phases:
    metrics += ("cpu_p95_us","wait_p50_us","wait_p95_us")
for case in cases:
    for version in versions:
        print(case,version,*(round(statistics.median(float(r[key]) for r in results
            if r["version"]==version and r["case"]==case),2)
            for key in metrics))
