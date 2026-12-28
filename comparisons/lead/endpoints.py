"""Check both endpoints outside timing. Requires Pillow."""
import sys
from pathlib import Path
from PIL import Image

def check(path, n, scene, phase):
    with Image.open(path) as image:
        assert image.size == (1280,800)
        rgba=image.convert('RGBA')
    ink=bytes((174,153,255,255))
    black=bytes((0,0,0,255))
    for i in range(n):
        dy=0 if scene=="Static" else 12*phase
        if scene=="Tiles" and i%2:
            dy=12-dy
        x,y=40+i%40*30,50+i//40*27+dy
        for dx,dy in [(13,11),(13,1),(13,21),(1,11),(24,11),(0,0),(27,11),(13,24)]:
            expected=ink if dx in (13,1,24) and dy!=24 else black
            pixel=bytes(rgba.getpixel((x+dx,y+dy)))
            if pixel!=expected:
                raise ValueError((path,i,dx,dy,pixel,expected))
    area=sum(rgba.getchannel("B").histogram()[128:])
    if not 565*n<=area<=590*n:
        raise ValueError((path,"area",area))

if __name__=="__main__":
    for engine in sys.argv[1:]:
        for n in [100,1000]:
            for scene in ["Static","Group","Tiles"]:
                for frame in [0,60]:
                    check(Path("target/sprint")/f"{engine}-{n}-{scene}-{frame}.png",n,scene,frame//60)
        print(engine,"validated")
