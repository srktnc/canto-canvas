# Retained drawing and composition

The main branch exposes optional drawing lists and a render graph alongside the existing `Ui::draw` and `Canvas::frame` APIs. For ordinary UI controls start with [the runtime guide](runtime.md). Use layers when different portions of a view change at different rates.

## Compose two layers

This example accepts an existing Canto GPU handle. Sizes passed to `add` are physical texture pixels. Bounds in a list or composite are logical coordinates.

```rust
use canto_canvas::{
    paint::{Color, DisplayList, Rect, graph::{Layer, Pass, RenderGraph}},
    ui::Ui,
    window::Gpu,
};
use std::time::Duration;

fn badge(gpu: &Gpu) -> Result<(RenderGraph, usize), String> {
    let mut graph = RenderGraph::new(gpu, 4 * 1024 * 1024);
    let mut base = DisplayList::default();
    base.fill(Rect::new(0., 0., 320., 100.), 12., Color::hex("151828"));
    let bg = graph.add([320, 100], Pass::List(base))?;
    let ui = Ui::parse("<Text>Ready</Text>", "Text{color:white;font-size:20px}")?;
    let text = graph.add([200, 48], Pass::View(Box::new(ui)))?;
    let label = Layer { source: text, bounds: Rect::new(24., 26., 200., 48.), opacity: 1. };
    let output = graph.add([320, 100], Pass::Composite(vec![
        Layer { source: bg, bounds: Rect::new(0., 0., 320., 100.), opacity: 1. },
        label,
    ]))?;
    graph.render(output, 1., Duration::ZERO)?;
    graph.set_layer(output, 1, Layer { opacity: 0.5, ..label })?;
    let stats = graph.render(output, 1., Duration::from_millis(16))?;
    assert_eq!((stats.drawn, stats.reused), (1, 2));
    Ok((graph, output))
}
```

Sample `graph.texture(output)` on the same device after rendering. A pass can only refer to earlier indices. Shared inputs draw once. Updating a view through `view_mut` marks it dirty. Changing a layer's bounds or alpha redraws the composite and preserves clean inputs. Use nondecreasing frame times and request more frames while `GraphStats::animating` is true. Layer size is fixed until the graph is rebuilt. The byte budget covers RGBA8 color targets. It excludes driver overhead, temporary effects, registered assets and instance buffers.

`Pass::View` paints retained elements. Its custom Canvas callbacks are empty. Use a list for separate recorded artwork. Lists can also replay directly in a Canvas frame. A missing named image fails validation before drawing. `prune_occluded` is optional for unit-scale or larger source-over drawing. It only removes fully covered fills and preserves text, edge pixels and clipped siblings.

## Buffer and asset lifetime

The batched rectangle path keeps one active run and up to seven idle runs per canvas. Idle GPU instance buffers default to a 16 MiB budget. Use `set_batch_cache_budget` and `instance_buffer_bytes` to tune or measure them. Transient runs can reuse storage while their contents are compared. The active draw buffer remains available at zero cache budget.

- `Canvas::load_image` accepts SVG, PNG, JPEG, GIF and WebP bytes. Files and network access remain host responsibilities.
- `paint::assets::ImageLoader` provides a native decoding worker with two queued jobs. `try_decode` returns a receiver. Poll it from the host and use `DecodedImage::install` between frames. Dropping the loader joins its worker.
- `ImageFrames::new` streams composited GIF, APNG and animated WebP frames with durations. The application controls playback. Reinstall a frame under the same name and dimensions to reuse the texture.
- `ImageCache` limits decoded CPU pixels by bytes and evicts least-recently used entries. Explicitly call `Canvas::unload_image` between frames for private GPU resources. Do not replace names shared by shader producers.
- Raster input is bounded to 64 MiB encoded, 16,384 pixels per axis and 16,777,216 pixels per image. The GPU can impose a smaller limit.

## Profiling

The inspector stores up to 60 typed samples. `Inspector::frames` exposes counts directly and `cpu_percentiles` returns nearest-rank p50 and p95. The JSON trace includes the latest actual style resolution, layout pass and measured leaf counts. These counts persist through clean layout calls. Draw statistics cover instanced boxes and CPU duration excludes GPU execution, presentation and the inspector.

The desktop application builder returns startup errors via `try_run_windows`. Embedded callers can use `Gpu::try_new`. Lost surfaces are recreated on the existing device. A lost device still requires the application to recreate its GPU resources.
