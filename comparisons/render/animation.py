"""Alternate prebuilt release binaries, run from repository root."""
import csv
import statistics
import subprocess
import sys
from pathlib import Path

def sample(version, suite):
    binary = Path("target/sprint") / f"{version}-{suite}"
    output = subprocess.check_output([binary], text=True, timeout=30, stderr=subprocess.DEVNULL)
    rows = list(csv.DictReader(output.splitlines()))
    if len(rows) != 6:
        raise ValueError(output)
    for r in rows:
        if suite == "clock":
            yield r["case"], r["count"], r["p50_us"], r["p95_us"]
        elif r["case"] in ("moving", "sparse", "rounded"):
            yield r["case"], "1000", r["total_p50_us"], r["total_p95_us"]

def main(before, after):
    rows = []
    for i in range(6):
        for version in [(before, after), (after, before)][i % 2]:
            for suite in ("clock", "render"):
                for result in sample(version, suite):
                    rows.append((i + 1, version, suite, *result))
    with Path(__file__).with_name(f"{after}.csv").open("w") as dst:
        writer = csv.writer(dst, lineterminator="\n")
        writer.writerow(["round", "version", "suite", "case", "count", "p50_us", "p95_us"])
        writer.writerows(rows)
    for key in sorted({row[2:5] for row in rows}):
        print(*key, *(statistics.median(float(row[col]) for row in rows
                  if row[1] == version and row[2:5] == key)
                  for version in (before, after) for col in (5, 6)))

if __name__ == "__main__":
    main(*sys.argv[1:])
