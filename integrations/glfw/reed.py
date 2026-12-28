"""Generate a three-joint, two-clip skin with shared rings and smooth weights."""
import json
import math
from pathlib import Path
import struct

blob=bytearray()
views=[]
accessors=[]

def add(values,kind,component=5126,**limits):
    width={"SCALAR":1,"VEC3":3,"VEC4":4,"MAT4":16}[kind]
    blob.extend(bytes(-len(blob)%4))
    fmt={5126:"f",5123:"H",5121:"B"}[component]
    block=struct.pack(f"<{len(values)}{fmt}",*values)
    views.append(dict(buffer=0,byteOffset=len(blob),byteLength=len(block)))
    blob.extend(block)
    accessors.append(dict(bufferView=len(views)-1,componentType=component,count=len(values)//width,type=kind,**limits))
    return len(accessors)-1

pos,norm,joints,weights,tri=[],[],[],[],[]
sides=24
rings=80
for i in range(rings+1):
    y=i*4/rings
    radius=0.27+0.055*math.cos(6*math.pi*y)
    slope=-0.33*math.pi*math.sin(6*math.pi*y)
    for j in range(sides):
        a=math.tau*j/sides
        x,z=math.sin(a),math.cos(a)
        pos.extend((radius*x,y,radius*z))
        norm.extend(v/math.sqrt(1+slope*slope) for v in (x,-slope,z))
        t=min(2,max(0,(y-0.55)/1.35))
        k=min(1,int(t))
        u=t-k
        u=u*u*(3-2*u)
        joints.extend((k,k+1,0,0))
        weights.extend((1-u,u,0.,0.))
        if i<rings:
            a=i*sides+j
            b=i*sides+(j+1)%sides
            tri.extend((a,b,a+sides,b,b+sides,a+sides))
attrs=dict(POSITION=add(pos,"VEC3",min=[-.325,0,-.325],max=[.325,4,.325]),
           NORMAL=add(norm,"VEC3"),JOINTS_0=add(joints,"VEC4",5121),WEIGHTS_0=add(weights,"VEC4"))
mesh=dict(primitives=[dict(attributes=attrs,indices=add(tri,"SCALAR",5123),material=0)])
bind=add([v for y in (0,-1.25,-2.5) for v in (1,0,0,0,0,1,0,0,0,0,1,0,0,y,0,1)],"MAT4")
clock=add([0,1,2,3,4],"SCALAR",min=[0],max=[4])
clips=[]
for name,angles in [("Breeze",[(0,0),(32,-58),(0,0),(-32,58),(0,0)]),
                    ("Bow",[(0,0),(-25,-45),(-10,-10),(-25,-45),(0,0)])]:
    samplers,channels=[],[]
    for k in range(2):
        vals=[]
        for pair in angles:
            r=math.radians(pair[k])*0.5
            vals.extend([0,0,math.sin(r),math.cos(r)])
        samplers.append(dict(input=clock,output=add(vals,"VEC4"),interpolation="LINEAR"))
        channels.append(dict(sampler=k,target=dict(node=k+2,path="rotation")))
    clips.append(dict(name=name,samplers=samplers,channels=channels))
doc=dict(asset={"version":"2.0"},scene=0,scenes=[dict(nodes=[0,1])],
    nodes=[dict(name="Reed",mesh=0,skin=0),dict(name="Root",children=[2]),
           dict(name="Stem",translation=[0,1.25,0],children=[3]),dict(name="Tip",translation=[0,1.25,0])],
    skins=[dict(inverseBindMatrices=bind,joints=[1,2,3],skeleton=1)],meshes=[mesh],animations=clips,
    materials=[dict(pbrMetallicRoughness=dict(baseColorFactor=[0.025,0.52,0.43,1.],roughnessFactor=.32,metallicFactor=.36))],
    accessors=accessors,bufferViews=views,buffers=[dict(byteLength=len(blob))])
def chunk(tag,data,pad):
    data+=pad*(-len(data)%4)
    return struct.pack("<I4s",len(data),tag)+data
body=chunk(b"JSON",json.dumps(doc).encode(),b" ")+chunk(b"BIN\0",blob,b"\0")
Path(__file__).with_suffix(".glb").write_bytes(struct.pack("<4sII",b"glTF",2,len(body)+12)+body)
