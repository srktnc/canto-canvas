"""Alternate saved render_sweep executables for phases 246 and 306."""
import csv
import io
import os
from pathlib import Path
import statistics
import subprocess
import sys

folder = Path(os.environ.get("CARGO_TARGET_DIR", "target")) / "refactor"
rows = []
cases = ["square", "rounded", "sparse", "moving", "display", "labels"]
for pair in range(int(sys.argv[2]) if len(sys.argv)>2 else 6):
    for phase in ([246, 306] if pair % 2 == 0 else [306, 246]):
        output = subprocess.check_output([folder / f"sweep-{phase}", "--phases"],
                                         text=True, timeout=45)
        samples = list(csv.DictReader(io.StringIO(output)))
        assert [s["case"] for s in samples] == cases
        rows.extend(dict(pair=pair+1, phase=phase, **s) for s in samples)

with Path(sys.argv[1]).open("x") as stream:
    writer = csv.DictWriter(stream, fieldnames=rows[0], lineterminator="\n")
    writer.writeheader()
    writer.writerows(rows)

print("| Case | Before p50 | After p50 | Change | Before p95 | After p95 |")
print("| --- | ---: | ---: | ---: | ---: | ---: |")
for case in cases:
    group = [r for r in rows if r["case"] == case]
    for key in ("box_draws", "uploaded", "reused", "instance_bytes", "upload_bytes"):
        assert len({r[key] for r in group}) == 1, (case, key)
    a, b, c, d = [
        statistics.median(float(r[key]) for r in group if r["phase"] == phase)
        for key in ("total_p50_us", "total_p95_us") for phase in (246, 306)
    ]
    print(f"| {case} | {a:.2f} | {b:.2f} | {100*(b/a-1):+.1f}% | {c:.2f} | {d:.2f} |")
