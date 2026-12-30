"""Alternate two release binaries with the same fixture. Record raw samples."""
import csv
from pathlib import Path
import statistics
import subprocess
import sys

before, after, name = sys.argv[1:]
rows = []
for run in range(8):
    for i in (run % 2, 1 - run % 2):
        data = subprocess.check_output([[before, after][i]], text=True, timeout=60)
        case, *values = data.strip().split(",")
        assert case == name
        rows.append([run+1, ("before", "after")[i], *map(float, values)])
with Path(__file__).with_name(name+".csv").open("x") as stream:
    writer = csv.writer(stream, lineterminator="\n")
    metrics = {"tree":["batch_ns"], "graph":["p50_us","p95_us"], "analysis":["p50_ns","p95_ns"]}[name]
    writer.writerow(["pair","version", *metrics])
    writer.writerows(rows)
for side in ("before", "after"):
    print(side, *(statistics.median(r[j+2] for r in rows if r[1] == side)
                  for j in range(len(metrics))))
