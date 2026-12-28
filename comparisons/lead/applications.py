"""Three native application workloads. Run from the checkout root after building."""
from pathlib import Path
import csv,json,re,statistics,subprocess,tempfile
base=Path("target/release")
folder=Path("comparisons/lead")
with (folder/'applications.csv').open("w") as dest, tempfile.TemporaryDirectory() as tmp:
    out=csv.writer(dest,lineterminator="\n")
    out.writerow(["run","case","samples","p50_ms","p95_ms"])
    for run in range(1,4):
        cases=["workbench","list","studio"]
        for name in cases[run-1:]+cases[:run-1]:
            if name=="studio":
                path=Path(tmp)/f"{run}.json"
                subprocess.run([base/'canto-studio','--trace',path],check=True,timeout=60)
                frames=json.loads(path.read_text())["frames"]
                assert len(frames)==60
                for field in ("cpu_ms","fenced_ms"):
                    values=sorted(f[field] for f in frames)
                    assert values[0]>0
                    out.writerow([run,"studio_"+field,60,round(values[29],4),round(values[56],4)])
            else:
                text=subprocess.check_output([base/'examples'/name,"--bench"],text=True,timeout=60)
                result=re.search(r'p50 ([\d.]+) ms\s+p95 ([\d.]+) ms',text)
                if not result: raise ValueError(text)
                out.writerow([run,name,120,*result.groups()])
with (folder/'applications.csv').open() as f: rows=list(csv.DictReader(f))
for name in sorted({r['case'] for r in rows}):
    print(name,*[statistics.median(float(r[key]) for r in rows if r['case']==name) for key in ['p50_ms','p95_ms']])
