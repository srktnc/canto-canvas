"""Run the local desktop probes. --mixed-dpi requires two distinct scales."""
import json
import platform
import subprocess
import sys
import time

backend = {"Darwin":"metal", "Linux":"vulkan", "Windows":"dx12"}[platform.system()]
for example, args in [("window_probe",sys.argv[1:]),("rhi_probe",[backend])]:
    start=time.monotonic()
    run=subprocess.run(["cargo","run","--quiet","--locked","--release","-p","canto-canvas",
                        "--features","desktop","--example",example,"--",*args],
                       check=True,stdout=subprocess.PIPE,text=True,timeout=360)
    print(json.dumps(dict(host=platform.system(), probe=example, args=args,
                          process_seconds=round(time.monotonic()-start,3),
                          output=run.stdout.splitlines())))
