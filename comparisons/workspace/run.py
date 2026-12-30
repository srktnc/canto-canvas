"""Run a release sweep for the current workspace state from its root."""
from pathlib import Path
import subprocess,csv,io,statistics,time,sys,json,math,os,shutil
phase=sys.argv[1]
out=Path(os.environ.get("CANTO_RESULTS","comparisons/workspace"))
if (out / f"{phase}.csv").exists():
    raise SystemExit("Choose a fresh phase name to preserve previous measurements")
target=Path(os.environ.get("CARGO_TARGET_DIR","target"))
out.mkdir(parents=True,exist_ok=True)
log=target/"refactor/log"/(phase+".log")
log.parent.mkdir(parents=True,exist_ok=True)
with log.open('w') as f:
    start=time.monotonic()
    subprocess.run(["cargo","build","--release","--locked","--offline","-p","canto-canvas","--example","render_sweep"],stdout=f,stderr=f,check=True)
    elapsed=round(time.monotonic()-start,3)
    meta=json.loads(subprocess.check_output(["cargo","metadata","--no-deps","--locked","--format-version","1"]))
    exe=target/"release/examples/render_sweep"
    saved=target/"refactor"/("sweep-"+phase)
    shutil.copy2(exe,saved)
    rows=[]
    for run in range(1,4):
        lines=subprocess.check_output([saved],text=True,stderr=f,timeout=40)
        samples=list(csv.DictReader(io.StringIO(lines)))
        assert [r["case"] for r in samples]==["square","rounded","sparse","moving","display","labels"]
        for row in samples:
            assert 0<float(row['cpu_p50_us'])<=float(row['total_p50_us'])<=float(row['total_p95_us'])<math.inf
            rows.append(dict(phase=phase,run=run,**row))
with (out/f"{phase}.csv").open("w") as f:
    w=csv.DictWriter(f,fieldnames=rows[0],lineterminator="\n")
    w.writeheader()
    w.writerows(rows)
summary=dict(phase=phase,packages=len(meta['workspace_members']),build_s=elapsed,exe_bytes=saved.stat().st_size)
for case in [r["case"] for r in samples]:
    summary[case]=statistics.median(float(r["total_p50_us"]) for r in rows if r["case"]==case)
print(summary)
with (out/'summary.csv').open('a') as f:
    w=csv.DictWriter(f,fieldnames=summary,lineterminator='\n')
    if f.tell()==0:w.writeheader()
    w.writerow(summary)
