"""Alternate fresh macOS release processes. RSS includes XML and Taffy."""
import csv
from pathlib import Path
import re
from statistics import median
import subprocess
import sys

versions = sys.argv[1:]
if len(versions) != 2:
    raise SystemExit("pass two binary prefixes")
rows = []
for count in (1000, 100000):
    for i in range(4):
        for version in versions if i % 2 == 0 else versions[::-1]:
            result = subprocess.run(
                ["/usr/bin/time", "-l", f"target/sprint/{version}-memory", str(count)],
                capture_output=True, text=True, check=True, timeout=90
            )
            values = result.stdout.strip().split(",")
            rss = re.search(r"(\d+)\s+maximum resident set size", result.stderr)
            if len(values) != 5 or int(values[0]) != count or not rss:
                raise ValueError(result)
            rows.append([i+1, version, *values, rss[1]])
    for version in versions:
        print(count, version, *(median(float(r[j]) for r in rows
              if r[1] == version and int(r[2]) == count) for j in range(3,8)), flush=True)
with Path(__file__).with_name(versions[1]+"-memory.csv").open("w") as f:
    out = csv.writer(f, lineterminator="\n")
    out.writerow(["run","version","elements","element_bytes","parse_ms","layout_ms","resize_ms","peak_rss_bytes"])
    out.writerows(rows)
