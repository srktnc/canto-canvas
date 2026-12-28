"""Read a six-round alternating sweep and print Markdown in microseconds."""
import csv
import sys
from pathlib import Path
from statistics import median

with Path(sys.argv[1]).open() as stream:
    rows = list(csv.DictReader(stream))
cases = list(dict.fromkeys(row["case"] for row in rows))
if len(cases) != 9:
    raise ValueError("Expected nine workload names")
print("| Case | Before p50 | After p50 | Before p95 | After p95 |")
print("| --- | ---: | ---: | ---: | ---: |")
for case in cases:
    values = []
    for metric in ("p50_us", "p95_us"):
        for version in ("before", "after"):
            samples = [r for r in rows if r["case"] == case and r["version"] == version]
            if sorted(int(s["round"]) for s in samples) != list(range(1, 7)):
                raise ValueError(f"Incomplete rounds for {case} {version}")
            values.append(median(float(s[metric]) for s in samples))
    print("|", case, "|", " | ".join(f"{x:.2f}" for x in values), "|")
