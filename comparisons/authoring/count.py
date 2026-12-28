"""Count authored source only. Shared input JSON and test drivers are excluded."""
import csv
import json
from pathlib import Path
import subprocess
import sys
import tiktoken

root = Path(__file__).resolve().parents[2]
out = csv.writer(sys.stdout, lineterminator="\n")
out.writerow(["case","framework","bytes","o200k_tokens"])
enc = tiktoken.get_encoding("o200k_base")
for name in ("mixer","queue","settings"):
    path = root / "recipes" / name
    for size in ["360x540", "900x540"]:
        result = json.loads(subprocess.check_output([
            root / "target/debug/canto","interact",path/"view.ui",path/"view.css",path/"steps.json",
            "--props",path/"view.props.json","--size",size]))
        if name == "queue":
            assert result["actions"][0]["event"] == "Open" and result["actions"][0]["target"].endswith("Artwork.png")
        print("Canto",name,size,"passed",file=sys.stderr)
    for framework, sources in [
        ("Canto",[path/"view.ui",path/"view.css"]),
        ("React",[Path(__file__).with_name(name+".jsx")]),
        ("Qt Quick",[Path(__file__).with_name(name+".qml")]),
    ]:
        bodies = [file.read_text() for file in sources]
        out.writerow([name,framework,sum(len(s.encode()) for s in bodies),sum(len(enc.encode(s)) for s in bodies)])
