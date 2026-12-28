"""Measure two prebuilt releases from the repository root."""
import csv
import math
from pathlib import Path
from statistics import median
import subprocess
import sys

versions = ("interleaved", sys.argv[1] if len(sys.argv) > 1 else "streams")
cases = ("rounded", "sparse", "moving", "opposite", "paint", "mixed")
expected = {
    "interleaved": (0, 144, 72000, 72000, 72000, 72000),
    versions[1]: (0, 16, 8000, 8000, 64000, 72000),
}
results = []
for run in range(8):
    for version in (versions if run % 2 == 0 else versions[::-1]):
        output = subprocess.check_output(
            [Path("target/sprint") / version, "--traffic"], text=True, timeout=30
        )
        rows = list(csv.DictReader(output.splitlines()))
        if tuple(row["case"] for row in rows) != cases:
            raise ValueError(output)
        for i, row in enumerate(rows):
            if (int(row["upload_bytes"]) != expected[version][i]
                    or int(row["uploaded"]) != (0, 2, 1000, 1000, 1000, 1000)[i]
                    or int(row["box_draws"]) != 1
                    or not 0 < float(row["cpu_p50_us"]) <= float(row["total_p50_us"])
                    <= float(row["total_p95_us"]) < math.inf):
                raise ValueError(row)
            results.append(dict(round=run + 1, version=version, **row))

name = "traffic" if versions[1]=="streams" else versions[1]
with Path(__file__).with_name(name+".csv").open("w") as out:
    writer = csv.DictWriter(out, fieldnames=results[0], lineterminator="\n")
    writer.writeheader()
    writer.writerows(results)
for case in cases:
    for version in versions:
        print(case, version, *(round(median(float(r[key]) for r in results
              if r["version"] == version and r["case"] == case), 2)
              for key in ("cpu_p50_us", "total_p50_us", "total_p95_us", "upload_bytes")))
