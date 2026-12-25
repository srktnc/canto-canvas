# Qt Quick reference

This separate macOS benchmark uses QML rectangles, the native Qt Quick scene graph, and Metal through PySide6. It uses the same dimensions, colors, counts, offsets, timeline, warm-up and percentile calculation as the [Rust comparison](../egui). It never shows a window.

Run from the Canto Canvas root with [uv](https://docs.astral.sh/uv/). The last argument is an optional directory for six endpoint PNGs.

```sh
UV_CACHE_DIR="$PWD/target/qt-cache" \
UV_PYTHON_INSTALL_DIR="$PWD/target/qt-python" \
QML_DISABLE_DISK_CACHE=1 \
uv run --no-project --python 3.12 --with PySide6-Essentials==6.12.1 \
  python comparisons/qt/bench.py target/qt-captures
```

The timer includes one Python property update, QML binding evaluation, Qt Quick polish, synchronization, rendering, submission, and a GPU wait. Tile geometry and all per-item bindings run in Qt. Python does not iterate through the tiles during measurement. The scene remains allocated between frames. Unlike the Rust paths, this process runs separately and cannot interleave submissions with the other engines.

[QQuickRenderControl](https://doc.qt.io/qt-6/qquickrendercontrol.html) renders to an RGBA8 target at device pixel ratio 1 and one sample. Each timed frame explicitly calls [QRhi::finish](https://doc.qt.io/qt-6/qrhi.html#finish) after submission. An untimed readback at both motion endpoints checks every tile center and the surrounding vertical gap. Corner antialiasing can differ across engines. A frame here means a forced render, even when the scene is static. These are wall-clock measurements, not presentation rates or isolated GPU times.
