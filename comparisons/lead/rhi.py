"""Compare the two primitive submission paths on the same Mac."""
from pathlib import Path
import csv, math, os, subprocess, statistics

os.chdir(Path(__file__).resolve().parents[2])
folder = Path("target/sprint")
bins = {"wgpu":"target/release/examples/rhi_probe", "metal":"target/sprint/metal"}
cases = ["static","group","tiles"]
rows = []
for run in range(1,7):
    for backend in (list(bins) if run % 2 else reversed(bins)):
        for p in folder.glob(backend+"-*.rgba"):
            p.unlink()
        result = subprocess.check_output([bins[backend]], text=True, timeout=30)
        lines = list(csv.reader(result.splitlines()))
        if [line[:2] for line in lines] != [[backend,case] for case in cases]:
            raise ValueError(result)
        for line in lines:
            low, high = map(float,line[2:])
            if not (0 < low <= high and math.isfinite(high)):
                raise ValueError(line)
            rows.append([run,*line])
    for case in cases:
        for frame in (0,13,19):
            a,b = [(folder/f"{name}-{case}-{frame}.rgba").read_bytes() for name in bins]
            if len(a)!=1280*800*4 or a!=b or a[:4]!=bytes([0,0,0,255]) or a[5120*70+212:5120*70+216]!=bytes([51,153,255,255]):
                raise ValueError((case,frame,len(a),len(b),sum(x!=y for x,y in zip(a,b))))
        first,repeat,last = [(folder/f"metal-{case}-{i}.rgba").read_bytes() for i in (0,13,19)]
        if first!=repeat or (first==last)!=(case=="static"):
            raise ValueError(case)
with Path(__file__).with_suffix(".csv").open("w") as f:
    out = csv.writer(f,lineterminator="\n")
    out.writerow(["round","backend","scene","p50_ms","p95_ms"])
    out.writerows(rows)
for case in cases:
    for backend in bins:
        print(case,backend,*[statistics.median(float(r[i]) for r in rows if r[1:3]==[backend,case]) for i in (3,4)])
