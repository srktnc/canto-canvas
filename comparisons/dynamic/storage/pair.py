"""Run two document_bench binaries in alternating order."""
import csv, io, statistics, subprocess, sys
from pathlib import Path
before, after, name = sys.argv[1:]
rows = []
for pair in range(6):
    for i in (pair % 2, 1 - pair % 2):
        data = subprocess.check_output([before, after][i], text=True, timeout=60)
        for row in csv.DictReader(io.StringIO(data)):
            rows.append(dict(pair=pair, version=["before", "after"][i], **row))
assert len(rows) == 144
with Path(__file__).with_name(name+".csv").open("x") as f:
    writer = csv.DictWriter(f, fieldnames=rows[0], lineterminator="\n")
    writer.writeheader()
    writer.writerows(rows)
for case in dict.fromkeys(r["case"] for r in rows):
    print(case, *(statistics.median(int(r["p50_ns"]) for r in rows if r["case"] == case and r["version"] == v)
                  for v in ("before", "after")))
