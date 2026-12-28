"""Build a self-contained glTF material fixture from analytic spheres and data maps."""
import json
import math
from pathlib import Path
import struct
import zlib

binary = bytearray()
views, accessors = [], []

def view(data):
    binary.extend(bytes(-len(binary)%4))
    views.append(dict(buffer=0,byteOffset=len(binary),byteLength=len(data)))
    binary.extend(data)
    return len(views)-1

def accessor(values, width, **kwargs):
    fmt = "H" if width==1 else "f"
    data = struct.pack(f"<{len(values)}{fmt}",*values)
    accessors.append(dict(bufferView=view(data),componentType=5123 if width==1 else 5126,
        count=len(values)//width,type={1:"SCALAR",2:"VEC2",3:"VEC3"}[width],**kwargs))
    return len(accessors)-1

def chunk(name,data):
    return struct.pack(">I",len(data))+name+data+struct.pack(">I",zlib.crc32(name+data))

def data_map(normal):
    # Tangent-space sine grooves and a two-region roughness/metalness chart.
    data=bytearray()
    for y in range(64):
        data.append(0)
        for x in range(64):
            if normal:
                a=0.66*math.sin((y+0.5)*math.tau/8)
                data.extend((128,round(127.5*(1+a)),round(127.5*(1+math.sqrt(1-a*a)))))
            else:
                data.extend((0,60,255) if (x//8+y//8)%2 else (0,218,0))
    png=b"\x89PNG\r\n\x1a\n"+chunk(b"IHDR",struct.pack(">IIBBBBB",64,64,8,2,0,0,0))+chunk(b"IDAT",zlib.compress(data))+chunk(b"IEND",b"")
    return dict(mimeType="image/png",bufferView=view(png))

positions, uv, indices = [], [], []
cols,rows=48,24
for y in range(rows+1):
    v=y/rows
    for x in range(cols+1):
        u=x/cols
        angle=(u-0.5)*math.tau
        r=math.sin(math.pi*v)
        positions.extend((r*math.sin(angle),math.cos(math.pi*v),r*math.cos(angle)))
        uv.extend((u,v))
        if y<rows and x<cols:
            a=y*(cols+1)+x
            b=a+cols+1
            if y>0: indices.extend((a,b,a+1))
            if y<rows-1: indices.extend((a+1,b,b+1))
pos=accessor(positions,3,min=[-1]*3,max=[1]*3)
coords=accessor(uv,2)
tile=accessor([2*v for v in uv],2)
tri=accessor(indices,1)
doc=dict(asset={"version":"2.0"},scene=0,scenes=[dict(nodes=list(range(6)))],
    nodes=[],meshes=[],materials=[],images=[data_map(True),data_map(False)],
    textures=[dict(source=i,sampler=0) for i in range(2)],samplers=[dict(minFilter=9987,magFilter=9729)],
    bufferViews=views,accessors=accessors,buffers=[dict(byteLength=len(binary))])
for i,(name,color,metal,rough) in enumerate([
        ("Polished copper",[0.96,0.39,0.16],1,0.22),
        ("Satin copper",[0.96,0.39,0.16],1,0.48),
        ("Brushed copper",[0.96,0.39,0.16],1,0.81),
        ("Ceramic",[0.07,0.47,0.44],0,0.32),
        ("Fluted ceramic",[0.07,0.47,0.44],0,0.32),
        ("Checkered alloy",[0.07,0.47,0.44],1,1)]):
    pbr=dict(baseColorFactor=color+[1],metallicFactor=metal,roughnessFactor=rough)
    material=dict(name=name,pbrMetallicRoughness=pbr)
    if i==4:material["normalTexture"]=dict(index=0,scale=0.65,texCoord=0)
    if i==5:pbr["metallicRoughnessTexture"]=dict(index=1,texCoord=1)
    doc["materials"].append(material)
    doc["nodes"].append(dict(name=name,mesh=i,translation=[(i%3-1)*2.32,1.15 if i<3 else -1.15,0]))
    doc["meshes"].append(dict(primitives=[dict(attributes=dict(POSITION=pos,NORMAL=pos,TEXCOORD_0=coords,TEXCOORD_1=tile),indices=tri,material=i)]))
def glb_chunk(tag,data,pad):
    data+=pad*(-len(data)%4)
    return struct.pack("<I4s",len(data),tag)+data
body=glb_chunk(b"JSON",json.dumps(doc).encode(),b" ")+glb_chunk(b"BIN\0",binary,b"\0")
Path(__file__).with_suffix(".glb").write_bytes(struct.pack("<4sII",b"glTF",2,len(body)+12)+body)
