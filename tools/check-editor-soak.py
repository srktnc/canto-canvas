"""Check the profiled editor_soak output, retaining the raw counters for review."""
import csv
import statistics
import sys

with open(sys.argv[1]) as f:
    rows = [{k: int(v) for k,v in row.items()} for row in csv.DictReader(f)]
if len(rows) < 20 or any((r["cycle"],r["editors"]) != (i//2,4 if i%2==0 else 0)
                         for i,r in enumerate(rows)) or len(rows)%2:
    raise SystemExit("Expected at least ten complete create/drop pairs")
idle = rows[1::2]
for key in ("known_surface_bytes","backend_textures","backend_buffers"):
    values = [r[key] for r in idle]
    if min(values)<0 or max(values[2:])>max(values[:2]) or (key=="known_surface_bytes" and any(values)):
        raise SystemExit(f"Check post-drop resources for {key}: {values}")
    print(key,min(values),max(values))
live=[r["live_rust_bytes"] for r in idle]
print("live_rust_bytes",min(live),max(live))
if statistics.median(live[-5:]) > statistics.median(live[:5])+65536:
    raise SystemExit("Post-drop median growth exceeds 64 KiB")
