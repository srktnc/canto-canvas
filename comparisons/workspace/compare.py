"""Compare two saved render sweeps on macOS and measure isolated build checks."""
import csv
import io
import os
from pathlib import Path
import re
import statistics
import subprocess
import tempfile
import time

root = Path(__file__).resolve().parents[2]
out = Path(os.environ.get("CANTO_RESULTS", root / "comparisons/workspace"))
cache = Path(os.environ.get("CARGO_TARGET_DIR", root / "target")).resolve() / "refactor"
labels = ("baseline", "176")


def save(filename, rows):
    with (out / filename).open("w") as stream:
        writer = csv.DictWriter(stream, fieldnames=rows[0], lineterminator="\n")
        writer.writeheader()
        writer.writerows(rows)


def benchmark():
    counters = {}
    rows = []
    for pair in range(6):
        for label in labels[::1 if pair % 2 == 0 else -1]:
            exe = cache / ("sweep-" + label)
            proc = subprocess.run(["/usr/bin/time", "-l", exe], text=True,
                                  capture_output=True, check=True, timeout=60)
            rss = int(re.search(r"(\d+)\s+maximum resident set size", proc.stderr)[1])
            samples = list(csv.DictReader(io.StringIO(proc.stdout)))
            assert len(samples) == 6 and rss > 0
            for sample in samples:
                name = sample["case"]
                work = tuple(sample[k] for k in ("box_draws", "uploaded", "reused", "instance_bytes"))
                assert counters.setdefault(name, work) == work, (name, work, counters[name])
                rows.append(dict(pair=pair+1, phase=label, rss_bytes=rss,
                                 exe_bytes=exe.stat().st_size, **sample))
    save("paired.csv", rows)
    for name in counters:
        for label in labels:
            group = [r for r in rows if r["case"] == name and r["phase"] == label]
            assert len(group) == 6
            print(name, label, *(round(statistics.median(float(r[k]) for r in group), 2)
                                  for k in ("cpu_p50_us", "total_p50_us", "total_p95_us", "rss_bytes")))


def builds():
    rows = []
    for label, revision in zip(labels, ("54d20f3", "HEAD")):
        with tempfile.TemporaryDirectory(dir=cache) as directory:
            source = Path(directory)
            archive = source / "source.tar"
            subprocess.run(["git", "archive", "-o", archive, revision], cwd=root, check=True)
            subprocess.run(["tar", "-xf", archive], cwd=source, check=True)
            env = dict(os.environ, CARGO_TARGET_DIR=str(source / "target"))
            for mode in ("clean", "unchanged", "touch-lib"):
                if mode == "touch-lib":
                    (source / "src/lib.rs").touch()
                start = time.monotonic()
                subprocess.run(["cargo", "check", "--locked", "--offline", "--lib",
                                "-p", "canto-canvas", "--quiet"], cwd=source,
                               env=env, check=True, timeout=300)
                rows.append(dict(phase=label, check=mode, seconds=round(time.monotonic()-start, 3)))
                print(rows[-1], flush=True)
    save("checks.csv", rows)


if __name__ == "__main__":
    benchmark()
    builds()
