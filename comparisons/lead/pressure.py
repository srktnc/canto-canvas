"""Compare two prebuilt release binaries with alternating order on macOS."""
from pathlib import Path
import csv,subprocess,re,sys
versions = ("before","after") if len(sys.argv)==1 else tuple(sys.argv[1:])
if len(versions)!=2:
    raise SystemExit("pass two binary prefixes")
out=Path("comparisons/lead/pressure.csv") if len(sys.argv)==1 else Path(f"comparisons/render/{versions[1]}-pressure.csv")
with out.open('w') as f:
    rows=csv.writer(f,lineterminator="\n")
    rows.writerow(["run","version","case","p50_ms","p95_ms","retained_cpu_bytes","retained_gpu_bytes","process_peak_rss"])
    for i in (1,2,3):
        for version in (versions if i%2 else versions[::-1]):
            result=subprocess.run(["/usr/bin/time","-l",f"target/sprint/{version}-pressure"],capture_output=True,text=True,check=True,timeout=90)
            host,gpu=re.search(r'host_instance_bytes=(\d+) gpu_instance_bytes=(\d+)',result.stderr).groups()
            rss=re.search(r'(\d+)\s+maximum resident set size',result.stderr)[1]
            values=list(csv.reader(result.stdout.splitlines()))[1:]
            if len(values)!=6: raise ValueError(values)
            for sample in values: rows.writerow([i,version,*sample,host,gpu,rss])
            print(i,version,host,gpu,rss,flush=True)
