"""Fail closed on missing, duplicated, non-finite or inverted measurements."""
from collections import defaultdict
from pathlib import Path
from statistics import median
import csv, math
folder=Path(__file__).resolve().parent
def summarize(files, output):
    data=defaultdict(list)
    for run in range(1,4):
        for prefix,labels in files.items():
            missing={(str(count),scene,path) for count in [100,1000]
                     for scene in ["Static","Group","Tiles"] for path in labels}
            with (folder/f"{prefix}-{run}.csv").open() as source:
                for row in csv.reader(source):
                    if not row or not row[0].isdigit():
                        continue
                    key=tuple(row[:3])
                    if key not in missing or len(row)!=5:
                        raise ValueError(row)
                    missing.remove(key)
                    p50,p95=map(float,row[3:])
                    if not (0<p50<=p95 and math.isfinite(p95)):
                        raise ValueError(row)
                    data[key].append((p50,p95))
            if missing:
                raise ValueError(missing)
    with (folder/output).open("w") as dest:
        print("tiles,scene,path,p50_ms,p95_ms",file=dest)
        for key,rows in sorted(data.items()):
            print(*key,*(f"{median(series):.3f}" for series in zip(*rows)),sep=",",file=dest)
if __name__=="__main__":
    summarize({"rust":["canto-ui","canto-canvas","canto-vector","egui","vello-gpu","skia-graphite"],
               "qt":["qt-quick"],"slint":["slint"],"gpui":["gpui"],"ra":["rasterizer"]},"summary.csv")
    summarize({"flutter":["flutter-readback"],"copy":["canto-readback"]},"readback.csv")
