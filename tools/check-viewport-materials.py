"""Exercise glTF data URIs, relative files and GLB image views on a native surface."""
import base64
import json
import os
from pathlib import Path
import struct
import subprocess
import sys
import tempfile

root = Path(__file__).resolve().parents[1]
exe = Path(sys.argv[1]).resolve() if len(sys.argv)>1 else root / "target/Canto Viewport.app/Contents/MacOS/canto-glfw"

def present(path, expected_error=None):
    result = subprocess.run([exe, path], env={**os.environ, "CANTO_SMOKE":"1"},
                            capture_output=True, text=True, timeout=30)
    if expected_error is None:
        if result.returncode:
            raise RuntimeError(result.stderr)
    elif result.returncode == 0 or expected_error not in result.stderr:
        raise RuntimeError((path,result.returncode,result.stderr))
    print(path.name, expected_error or "presented")

def chunk(kind, payload, pad):
    payload += pad * (-len(payload) % 4)
    return struct.pack("<I4s",len(payload),kind) + payload

source=root/"integrations/glfw/swatches.gltf"
present(source)
present(source.with_name("filtering.gltf"))
present(source.with_name("transparency.gltf"))
present(source.with_name("finishes.glb"))
present(source.with_name("reed.glb"))
present(source.with_name("bloom.glb"))
present(source.with_name("bud.glb"))
doc=json.loads(source.read_text())
png=base64.b64decode(doc["images"][0]["uri"].split(",")[1])
geometry=base64.b64decode(doc["buffers"][0]["uri"].split(",")[1])
with tempfile.TemporaryDirectory() as tmp:
    folder=Path(tmp)
    (folder/"colors.png").write_bytes(png)
    (folder/"panels.bin").write_bytes(geometry)
    doc["images"][0]["uri"]="colors.png"
    doc["buffers"][0]["uri"]="panels.bin"
    path=folder/"relative.gltf"
    path.write_text(json.dumps(doc))
    present(path)
    doc["materials"][0]["pbrMetallicRoughness"]["baseColorTexture"]["texCoord"]=0
    path.write_text(json.dumps(doc))
    present(path,"missing texture coordinates")
    doc["materials"][0]["pbrMetallicRoughness"]["baseColorTexture"]["texCoord"]=1
    binary=geometry+png
    doc["buffers"]=[{"byteLength":len(binary)}]
    doc["images"]=[{"bufferView":len(doc["bufferViews"]),"mimeType":"image/png"}]
    doc["bufferViews"].append({"buffer":0,"byteOffset":len(geometry),"byteLength":len(png)})
    payload=chunk(b"JSON",json.dumps(doc).encode(),b" ")+chunk(b"BIN\0",binary,b"\0")
    path=folder/"embedded.glb"
    path.write_bytes(struct.pack("<4sII",b"glTF",2,len(payload)+12)+payload)
    present(path)
