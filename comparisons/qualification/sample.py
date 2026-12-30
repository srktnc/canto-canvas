"""Record bounded, separate process samples of the release probes on macOS."""
import csv
import io
from pathlib import Path
import re
import subprocess
import sys

directory, label = sys.argv[1:]
with Path(__file__).with_name(label + ".csv").open("x") as stream:
    writer = csv.writer(stream, lineterminator="\n")
    writer.writerow(["round","probe","case","p50_ns","p95_ns","process_peak_bytes"])
    for n in range(1, 4):
        for name in ("render_sweep", "dynamic_bench", "style_sweep", "document_bench"):
            args = ["--phases"] if name == "render_sweep" else []
            run = subprocess.run(["/usr/bin/time", "-l", str(Path(directory)/name), *args],
                                 timeout=60, capture_output=True, text=True, check=True)
            peak = re.search(r"(\d+)\s+maximum resident set size", run.stderr)[1]
            for row in csv.DictReader(io.StringIO(run.stdout)):
                def ns(p):
                    for key in ("total_"+p+"_us", p+"_us", p+"_ns", "total_ns"):
                        if key in row:
                            return round(float(row[key]) * (1000 if key.endswith("us") else 1))
                    raise KeyError(p)
                writer.writerow([n, name, row["case"], ns("p50"), ns("p95"), peak])
