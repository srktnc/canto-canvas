"""Collect matched 3-run medians from Canto/egui and Qt benchmarks."""
from pathlib import Path
from statistics import median
import csv
import sys

def report(folder):
    expected = {(str(count), scene, engine)
                for count in [100, 1000]
                for scene in ["Static", "Group", "Tiles"]
                for engine in ["canto-ui", "canto-vector", "canto-canvas", "egui", "qt-quick"]}
    groups = {key: [] for key in expected}
    for i in range(1, 4):
        seen = set()
        for label in ["rust", "qt"]:
            with (folder / f"{label}-{i}.csv").open() as source:
                for row in csv.reader(source):
                    if not row or not row[0].isdigit():
                        continue
                    key = tuple(row[:3])
                    if key in seen or key not in expected or len(row) != 5:
                        raise ValueError(row)
                    seen.add(key)
                    groups[key].append(list(map(float, row[3:])))
        if seen != expected:
            raise ValueError(f"missing rows in run {i}: {expected - seen}")
    print("tiles,scene,engine,median_p50_ms,median_p95_ms")
    for key, results in sorted(groups.items()):
        print(",".join([*key, *(f"{median(x):.3f}" for x in zip(*results))]))

if __name__ == "__main__":
    report(Path(sys.argv[1]))
