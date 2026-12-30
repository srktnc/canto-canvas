"""Run two release dynamic_bench executables in alternating order."""
import csv
import io
from pathlib import Path
import statistics
import subprocess
import sys

before, after, label = sys.argv[1:]
rows = []
for pair in range(8):
    for side in ([0, 1] if pair % 2 == 0 else [1, 0]):
        output = subprocess.check_output([before, after][side], text=True, timeout=45)
        cases = list(csv.DictReader(io.StringIO(output)))
        assert [c["case"] for c in cases] == ["tail", "middle", "paint_class", "change_text", "editor_frame"]
        for case in cases:
            rows.append(dict(pair=pair+1, version=["before", "after"][side], **case))
with Path(__file__).with_name(label+".csv").open("x") as stream:
    writer = csv.DictWriter(stream, fieldnames=rows[0], lineterminator="\n")
    writer.writeheader()
    writer.writerows(rows)
for case in cases:
    for version in ("before", "after"):
        group = [r for r in rows if r["case"] == case["case"] and r["version"] == version]
        print(case["case"], version, *(statistics.median(int(r[k]) for r in group)
                                       for k in ("cpu_ns", "total_ns", "p95_ns")))
