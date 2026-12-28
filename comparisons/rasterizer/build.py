"""Build against the offscreen renderer of the pinned upstream checkout."""
import pathlib
import subprocess

root=pathlib.Path(__file__).resolve().parents[2]
source=root/"target/Rasterizer"
out=root/"target/sprint"
out.mkdir(exist_ok=True,parents=True)
revision="2be4bc165fb9b04cfc4f8d792ba3b5e071bda3e3"
if subprocess.check_output(["git","rev-parse","HEAD"],cwd=source,text=True).strip()!=revision:
    raise SystemExit("Expected Rasterizer commit "+revision)
if subprocess.check_output(["git","status","--porcelain"],cwd=source):
    raise SystemExit("Use an unmodified Rasterizer checkout")
cpp=source/"Package/Sources/RasterizerCpp"
include=cpp/"include"
# Compile their Metal shader at runtime, outside the timed region. Only the
# upstream renderer and its texture cache are needed, not its build script.
bench=(source/"Benchmarks/bench.sh").read_text()
renderer=bench[bench.index("struct TextureCache {"):bench.index("#pragma mark - Bench\n")]
renderer=renderer.replace("newLibraryWithURL:[NSURL fileURLWithPath:@(metallib)]", "newLibraryWithSource:[NSString stringWithUTF8String:metallib] options:nil")
shader=(include/"Shaders.metal").read_text().replace('#import "Rasterizer.h"',(include/"Rasterizer.h").read_text())
generated=out/"upstream.hpp"
generated.write_text((source/"LICENSE.txt").read_text().join(["/*\n","\n*/\n"])+renderer+'\nstatic const char *shader=R"SHADER('+shader+')SHADER";\n')
subprocess.run(["clang","-O3","-c",cpp/"xxhash.c","-I",include,"-o",out/"xxhash.o"],check=True)
flags=['-DRA_'+name+'=1' for name in 'CLIP_MASK CLIP_CLEAR_CELLS CLIP_IN_PASS BLEND IMAGES CLIP_RULE PATH_DATA BLEND_BATCHES EDGES_HEIGHT CONTEXT_LIMIT'.split()]
cmd=["clang++","-O3","-std=c++17","-fobjc-arc","-Wno-deprecated-declarations",*flags,
     "-I",include,"-I",out,root/"comparisons/rasterizer/tiles.mm",out/"xxhash.o"]
for fw in "Foundation Metal QuartzCore CoreGraphics CoreText ImageIO CoreServices".split():
    cmd.extend(["-framework",fw])
subprocess.run([*cmd,"-o",out/"ra-tiles"],check=True)
