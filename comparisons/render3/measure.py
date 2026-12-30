"""Run a Canto example and preserve parseable measurement rows."""
import argparse, csv, io, os, pathlib, subprocess, sys, time
p=argparse.ArgumentParser()
p.add_argument("phase", type=int)
p.add_argument("example", nargs="?",default="render_sweep")
p.add_argument("--release",action="store_true")
p.add_argument("--out",type=pathlib.Path,default=pathlib.Path(__file__).parent)
args=p.parse_args()
folder=args.out
folder.mkdir(parents=True,exist_ok=True)
path=folder/f"{args.phase}.csv"
if path.exists():sys.exit("Output exists. Use a fresh --out directory.")
cmd=["cargo","build","--locked","-p","canto-canvas","--example",args.example]
if args.example=="profile":cmd.extend(["--features","profiling"])
if args.release:cmd.append("--release")
subprocess.run(cmd,check=True)
exe=pathlib.Path(os.getenv("CARGO_TARGET_DIR","target"))/("release" if args.release else "debug")/"examples"/args.example
start=time.monotonic()
out=subprocess.check_output([str(exe)]+(["--phases"] if args.example=="render_sweep" else ["--timestamps","--csv"] if args.example=="profile" else ["--paced"] if args.example=="present_probe" else []),text=True,timeout=90)
rows=list(csv.reader(io.StringIO(out)))
assert len(rows)>1 and all(len(row)==len(rows[0]) for row in rows), rows
if args.example=="render_sweep":
    assert [r[0] for r in rows[1:]]==["square","rounded","sparse","moving","display","labels"]
    assert all(0<float(r[1])<=float(r[2])<=float(r[3]) for r in rows[1:])
path.write_text(out)
print(args.phase,args.example,round(time.monotonic()-start,3),rows[-1])
