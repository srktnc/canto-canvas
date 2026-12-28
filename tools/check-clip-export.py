"""Compare an exported clip with the Bloom preview on the same GPU."""
from pathlib import Path
import subprocess
import sys
import tempfile
from PIL import Image

root=Path(__file__).resolve().parents[1]
exe=Path(sys.argv[1]).resolve()
reference=Path(sys.argv[2]).resolve()
with tempfile.TemporaryDirectory() as tmp:
    out=Path(tmp)/"clip.png"
    args=[exe,"--export",root/"integrations/glfw/bloom.glb",out,"--fps","25","--camera","0.18,0.1,2.4"]
    subprocess.run(args,check=True,timeout=90)
    with Image.open(out) as clip, Image.open(reference) as preview:
        if clip.n_frames!=100 or clip.info["loop"]!=0 or clip.size!=preview.size:
            raise ValueError("unexpected timing or dimensions")
        first=clip.convert("RGBA").tobytes()
        for i in range(100):
            clip.seek(i)
            if clip.info["duration"]!=40:
                raise ValueError(("frame delay",i))
            if i==18:
                # The front-end preview samples this model at t = 0.72 s.
                pixels=clip.convert("RGBA").tobytes()
                if pixels==first or pixels!=preview.convert("RGBA").tobytes():
                    raise ValueError("preview mismatch")
    saved=out.read_bytes()
    if subprocess.run(args,capture_output=True,timeout=30).returncode==0 or out.read_bytes()!=saved:
        raise ValueError("overwrote existing output")
    out.unlink()
    for invalid in [["--clip","99"],["--camera","0,0,3"],["--size","0x10"]]:
        if subprocess.run(args+invalid,capture_output=True,timeout=30).returncode==0 or out.exists():
            raise ValueError(invalid)
    print("100 frames, exact preview match, overwrite and invalid input guards passed")
