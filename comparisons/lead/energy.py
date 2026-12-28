"""Measure a fixed request count between two child-process barriers on macOS."""
import csv,subprocess
from pathlib import Path
import selectors
def read(proc):
    with selectors.DefaultSelector() as s:
        s.register(proc.stdout,selectors.EVENT_READ)
        if not s.select(30):raise TimeoutError("energy workload")
    return proc.stdout.readline().strip()
def sample(proc):
    return [int(x) for x in subprocess.check_output(["target/sprint/energy",str(proc.pid)],text=True).split(",")]
with Path("comparisons/lead/energy.csv").open("w") as file:
    out=csv.writer(file,lineterminator="\n")
    out.writerow(["round","version","requests","frames","wall_ms","energy_nj","instructions","cycles"])
    for i in range(4):
        for name in (["before","after"] if i%2==0 else ["after","before"]):
            proc=subprocess.Popen([f"target/sprint/{name}-energy"],stdin=subprocess.PIPE,stdout=subprocess.PIPE,text=True)
            try:
                assert read(proc)=="ready"
                start=sample(proc)
                proc.stdin.write("\n");proc.stdin.flush()
                frames,elapsed=read(proc).split(",")
                end=sample(proc)
                proc.stdin.close()
                assert proc.wait(10)==0
                assert int(frames)==(600 if name=="before" else 10)
                out.writerow([i+1,name,600,frames,elapsed,*(b-a for a,b in zip(start,end))])
            finally:
                if proc.poll() is None:proc.kill();proc.wait()
