"""Native Qt Quick offscreen Metal comparison, with a GPU wait on every frame."""
import sys
from pathlib import Path
from time import perf_counter_ns

import PySide6
from PySide6.QtCore import QSize, QUrl
from PySide6.QtGui import (
    QGuiApplication, QImage, QRhi, QRhiReadbackResult, QRhiRenderBuffer,
    QRhiTexture, QRhiTextureRenderTargetDescription,
)
from PySide6.QtQml import QQmlComponent, QQmlEngine
from PySide6.QtQuick import (
    QQuickRenderControl, QQuickRenderTarget, QQuickWindow, QSGRendererInterface,
)

W, H = 1280, 800
WARMUP, SAMPLES = 20, 120


def check(pixels, count, mode, phase):
    tile = bytes((174, 153, 255, 255))
    black = bytes((0, 0, 0, 255))
    if len(pixels) != W * H * 4 or pixels[:4] != black:
        raise RuntimeError("Expected opaque black 1280 x 800 RGBA8 target")
    for index in range(count):
        shift = phase
        if mode == "static":
            shift = 0
        elif mode == "individual" and index % 2:
            shift = 1 - phase
        x = 40 + (index % 40) * 30 + 13
        y = 50 + (index // 40) * 27 + int(shift * 12)
        for row, color in [(y - 1, black), (y + 11, tile), (y + 23, black)]:
            start = (row * W + x) * 4
            if pixels[start:start+4] != color:
                raise RuntimeError(
                    f"unexpected color {pixels[start:start+4]} at {(x, row)} "
                    f"for {index=}, {phase=}"
                )


def run():
    output_path = Path(sys.argv[1]) if len(sys.argv) > 1 else None
    if output_path:
        output_path.mkdir(parents=True, exist_ok=True)
    app = QGuiApplication([])
    QQuickWindow.setGraphicsApi(QSGRendererInterface.GraphicsApi.Metal)
    control = QQuickRenderControl()
    window = QQuickWindow(control)
    window.setGeometry(0, 0, W, H)
    control.setSamples(1)
    if not control.initialize():
        raise RuntimeError("Qt Quick render control initialization failed")
    rhi = control.rhi()
    if rhi.backend() != QRhi.Implementation.Metal:
        raise RuntimeError(f"expected Metal, got {rhi.backend()}")
    driver = rhi.driverInfo()
    print("Qt", PySide6.__version__, bytes(driver.deviceName).decode(), "Metal, RGBA8 1280x800")
    texture = rhi.newTexture(
        QRhiTexture.Format.RGBA8, QSize(W, H), 1,
        QRhiTexture.Flag.RenderTarget | QRhiTexture.Flag.UsedAsTransferSource,
    )
    depth = rhi.newRenderBuffer(QRhiRenderBuffer.Type.DepthStencil, QSize(W, H), 1)
    if not (texture.create() and depth.create()):
        raise RuntimeError("could not create RGBA8 render attachments")
    desc = QRhiTextureRenderTargetDescription(texture, depth)
    target = rhi.newTextureRenderTarget(desc)
    render_pass = target.newCompatibleRenderPassDescriptor()
    target.setRenderPassDescriptor(render_pass)
    if not target.create():
        raise RuntimeError("could not create render target")
    output = QQuickRenderTarget.fromRhiRenderTarget(target)
    output.setDevicePixelRatio(1.)
    window.setRenderTarget(output)
    engine = QQmlEngine()
    source = Path(__file__).resolve().with_name("Tiles.qml")
    component = QQmlComponent(engine, QUrl.fromLocalFile(str(source)))
    if not component.isReady():
        raise RuntimeError(component.errorString())

    def frame(index, capture=False):
        phase = 1 - abs((index % 120) / 60 - 1)
        if not root.setProperty("phase", phase):
            raise RuntimeError("missing phase property")
        control.polishItems()
        control.beginFrame()
        control.sync()
        control.render()
        if capture:
            result = QRhiReadbackResult()
            batch = rhi.nextResourceUpdateBatch()
            batch.readBackTexture(texture, result)
            control.commandBuffer().resourceUpdate(batch)
        control.endFrame()
        # endFrame may return without waiting when no readback is scheduled.
        if rhi.finish() != QRhi.FrameOpResult.FrameOpSuccess:
            raise RuntimeError("GPU wait failed")
        if capture:
            pixels = bytes(result.data)
            check(pixels, count, mode, phase)
            if output_path and index == 60:
                path = output_path / f"qt-{count}-{label}.png"
                if not QImage(pixels, W, H, W * 4, QImage.Format.Format_RGBA8888).save(str(path)):
                    raise RuntimeError(f"failed to write {path}")

    print(f"{WARMUP} warmups, {SAMPLES} samples per row. Wall time in ms.")
    print("tiles,scene,path,p50_ms,p95_ms")
    try:
        for count in (100, 1000):
            for mode, label in (("static", "Static"), ("group", "Group"), ("individual", "Tiles")):
                root = component.createWithInitialProperties(dict(count=count, mode=mode))
                if root is None:
                    raise RuntimeError(component.errorString())
                root.setParentItem(window.contentItem())
                frame(0, True)
                frame(60, True)
                for i in range(SAMPLES - WARMUP, SAMPLES):
                    frame(i)
                times = []
                for i in range(SAMPLES):
                    start = perf_counter_ns()
                    frame(i)
                    times.append((perf_counter_ns() - start) / 1e6)
                times.sort()
                p50, p95 = (times[(q * SAMPLES + 99) // 100 - 1] for q in (50, 95))
                print(f"{count},{label},qt-quick,{p50:.3f},{p95:.3f}")
                root.setParentItem(None)
                del root
    finally:
        window.setRenderTarget(QQuickRenderTarget())
        target.destroy()
        render_pass.destroy()
        depth.destroy()
        texture.destroy()
        control.invalidate()


if __name__ == "__main__":
    run()
