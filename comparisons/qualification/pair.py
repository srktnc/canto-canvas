"""Alternate saved interaction_bench binaries. Never overwrite measurements."""
import csv
import io
from pathlib import Path
import statistics
import subprocess
import sys

before, after, label, *cases = sys.argv[1:]
rows = []
for n in range(8):
    for i in (n % 2, 1 - n % 2):
        data = subprocess.check_output([[before, after][i]], text=True, timeout=60)
        for row in csv.DictReader(io.StringIO(data)):
            if row["case"] in cases:
                rows.append(dict(pair=n+1, version=["before","after"][i], **row))
assert len(rows) == len(cases)*16
with Path(__file__).with_name(label+".csv").open("x") as f:
    w = csv.DictWriter(f, fieldnames=rows[0], lineterminator="\n")
    w.writeheader()
    w.writerows(rows)
for case in cases:
    for version in ("before","after"):
        group = [row for row in rows if row["case"]==case and row["version"]==version]
        assert len(group)==8
        print(case, version, *(statistics.median(int(row[key]) for row in group)
             for key in ("cpu_ns","total_ns","p95_ns")))
