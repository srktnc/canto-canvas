# Rasterizer Metal workload

Use the MIT-licensed [Rasterizer source](https://github.com/mindbrix/Rasterizer/tree/2be4bc165fb9b04cfc4f8d792ba3b5e071bda3e3). Keep it outside the distributed crate.

```sh
git clone https://github.com/mindbrix/Rasterizer.git target/Rasterizer
git -C target/Rasterizer checkout --detach 2be4bc165fb9b04cfc4f8d792ba3b5e071bda3e3
python3 comparisons/rasterizer/build.py
target/sprint/ra-tiles
python3 comparisons/lead/endpoints.py ra
```

The builder takes the offscreen encoder and texture cache from the pinned upstream benchmark, preserves its MIT notice in the local header and uses the device's runtime Metal compiler instead of a precompiled library. It does not execute the upstream shell script. All shader compilation is outside the timer. The scene retains one rounded path, sets a Y flip to match top-left coordinates, changes the list transform for Group and changes each draw transform for Tiles. The BGRA8 target is read back outside timing. The endpoint validator needs Pillow.
