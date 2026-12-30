"""Alternate two release render_sweep binaries and keep per-process percentiles."""
import csv
import io
import statistics
import subprocess
import sys
from pathlib import Path

before, after, name = sys.argv[1:]
rows = []
for pair in range(8):
    for side in ([0, 1] if pair % 2 == 0 else [1, 0]):
        output = subprocess.check_output([[before, after][side], "--phases"], text=True, timeout=45)
        cases = {r["case"]: r for r in csv.DictReader(io.StringIO(output))}
        for case in ("display", "labels"):
            rows.append(dict(pair=pair+1, version=["before", "after"][side], **cases[case]))
with Path(__file__).with_name(name+".csv").open("x") as stream:
    writer = csv.DictWriter(stream, fieldnames=rows[0], lineterminator="\n")
    writer.writeheader()
    writer.writerows(rows)
for case in ("display", "labels"):
    for version in ("before", "after"):
        group = [r for r in rows if r["case"] == case and r["version"] == version]
        print(case, version, *(round(statistics.median(float(r[k]) for r in group), 2)
                               for k in ("cpu_p50_us", "wait_p50_us", "total_p50_us", "total_p95_us")))
