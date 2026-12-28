"""Two instances of a shared shape, one with joints. Reuse Reed's mesh writer."""
import json
import math
from pathlib import Path
import runpy
import struct

reed=runpy.run_path(str(Path(__file__).with_name("reed.py")))
doc=reed["doc"]
add=reed["add"]
blob=reed["blob"]
positions=reed["pos"]
normals=reed["norm"]
targets=[]
for petals in (0,5):
    delta=[]
    normal=[]
    for i in range(0,len(positions),3):
        x,y,z=positions[i:i+3]
        a=math.atan2(x,z)
        k=math.pi/4
        bulge=math.sin(y*k)**2
        form=0.68 if not petals else 0.52+0.36*math.cos(petals*a+2*y)
        radius=0.27+bulge*form
        dy=k*math.sin(2*y*k)*form
        da=0.
        if petals:
            dy-=0.72*bulge*math.sin(petals*a+2*y)
            da=-0.36*petals*bulge*math.sin(petals*a+2*y)
        delta.extend((radius*math.sin(a)-x,0,radius*math.cos(a)-z))
        n=(math.sin(a)-da*math.cos(a)/radius,-dy,math.cos(a)+da*math.sin(a)/radius)
        length=math.sqrt(sum(v*v for v in n))
        normal.extend(v/length-normals[i+j] for j,v in enumerate(n))
    targets.append(dict(POSITION=add(delta,"VEC3",min=[min(delta[i::3]) for i in range(3)],max=[max(delta[i::3]) for i in range(3)]),
                        NORMAL=add(normal,"VEC3")))
doc["meshes"][0]["primitives"][0]["targets"]=targets
doc["meshes"][0]["weights"]=[0.,0.]
doc["nodes"][0]["name"]="Bend"
doc["nodes"][1]["translation"]=[-1.35,0.,0.]
doc["nodes"].append(dict(name="Bloom",mesh=0,translation=[1.35,0.,0.],weights=[0.4,0.]))
doc["scenes"][0]["nodes"].append(4)
for k,clip in enumerate(doc["animations"]):
    clip["name"]=["Petals","Pulse"][k]
    for node in (0,4):
        values=[0,0, 1,0, 0,1, 1,0, 0,0] if (node==0) == (k==0) else [0,1, 0,0, 1,0, 0,0, 0,1]
        clip["channels"].append(dict(sampler=len(clip["samplers"]),target=dict(node=node,path="weights")))
        clip["samplers"].append(dict(input=reed["clock"],output=add(values,"SCALAR"),interpolation="LINEAR"))
doc["buffers"][0]["byteLength"]=len(blob)
chunk=reed["chunk"]
body=chunk(b"JSON",json.dumps(doc).encode(),b" ")+chunk(b"BIN\0",blob,b"\0")
Path(__file__).with_suffix(".glb").write_bytes(struct.pack("<4sII",b"glTF",2,len(body)+12)+body)

# A static mesh with no skeleton or animation must still honor its defaults.
doc["nodes"]=[dict(name="Bud",mesh=0,weights=[0.,1.]),dict(name="Pod",mesh=0,translation=[2.5,0.,0.])]
doc["scenes"]=[dict(nodes=[0,1])]
doc.pop("skins")
doc.pop("animations")
doc["meshes"][0]["weights"]=[1.,0.]
attrs=doc["meshes"][0]["primitives"][0]["attributes"]
attrs.pop("JOINTS_0")
attrs.pop("WEIGHTS_0")
body=chunk(b"JSON",json.dumps(doc).encode(),b" ")+chunk(b"BIN\0",blob,b"\0")
Path(__file__).with_name("bud.glb").write_bytes(struct.pack("<4sII",b"glTF",2,len(body)+12)+body)
