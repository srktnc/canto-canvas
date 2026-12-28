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

The batched rectangle path keeps one active run and up to 31 idle runs per canvas. Idle GPU instance buffers default to a 16 MiB budget. Use `set_batch_cache_budget` and `instance_buffer_bytes` to tune or measure them. Transient runs can reuse storage while their contents are compared. The active draw buffer remains available at zero cache budget.

Adjacent cache hits in a box-only UI traversal can share one ordered render pass. A cache miss, transient run, vector drawing or custom callback ends the pending pass. The runtime also submits before returning from `Ui::draw_at`, so a second call can safely change the same translation buffer. `Canvas::box_submissions()` counts queue submissions containing box work during the last frame. `Canvas::batch_stats().draws` still counts individual draws. See [the panel sweep](../comparisons/render/README.md#multiple-retained-panels).

With standalone `canto_render::Boxes`, use `replay` only after a keyed hit. Collect bundles with distinct buffers for a single target, call `encode_replays` with that target and the shared scissor, then submit. Submit pending work before updating a previously used run or recycling storage after a cache miss. The existing `draw` method remains available for single draws.

- `Canvas::load_image` accepts SVG, PNG, JPEG, GIF and WebP bytes. Files and network access remain host responsibilities.
- `paint::assets::ImageLoader` provides a native decoding worker with two queued jobs. `try_decode` returns a receiver. Poll it from the host and use `DecodedImage::install` between frames. Dropping the loader joins its worker.
- `ImageFrames::new` streams composited GIF, APNG and animated WebP frames with durations. The application controls playback. Reinstall a frame under the same name and dimensions to reuse the texture.
- `ImageCache` limits decoded CPU pixels by bytes and evicts least-recently used entries. Explicitly call `Canvas::unload_image` between frames for private GPU resources. Do not replace names shared by shader producers.
- Raster input is bounded to 64 MiB encoded, 16,384 pixels per axis and 16,777,216 pixels per image. The GPU can impose a smaller limit.

## Profiling

The inspector stores up to 60 typed samples. `Inspector::frames` exposes counts directly and `cpu_percentiles` returns nearest-rank p50 and p95. The JSON trace includes the latest actual style resolution, layout pass and measured leaf counts. These counts persist through clean layout calls. Draw statistics cover instanced boxes and CPU duration excludes GPU execution, presentation and the inspector.

The desktop application builder returns startup errors via `try_run_windows`. Embedded callers can use `Gpu::try_new`. Lost surfaces are recreated on the existing device. A lost device still requires the application to recreate its GPU resources.

## Autonomous CSS motion and high dynamic range layers

Call `ui.try_layout(width, height)?` and then `ui.gpu_keyframes(gpu, graph.format())?` to compile a layer. Add it with `graph.add(size, Pass::Keyframes(Box::new(layer)))?`, or call `layer.render(gpu, target, seconds, scale)?` directly. This path evaluates time, delay, direction, iterations, easing, opacity, color, translation, rotation and uniform scale in the vertex shader. Each draw transfers a 32-byte frame uniform. The host still schedules and submits frames.

This is an opt-in snapshot for solid boxes with untransformed static parents, one animation per leaf, endpoint keyframes and linear, cubic Bézier or CSS step timing (including jump-start, jump-end, jump-none and jump-both). Both procedural tracks and CSS keyframes issue a four-vertex triangle strip per instance, down from six separate vertices per box. This reduces vertex invocations by a third while preserving ordered alpha blending. Measure synchronized frame times with `cargo run --release --locked --example tracks`. Recompile after layout or style changes. For hit testing, lifecycle callbacks, reduced motion, additional stops and complex content, keep the view on the standard UI path. Unsupported views return an error during compilation.

Use `RenderGraph::half_float` to create RGBA16Float color targets at eight bytes per pixel. Sample them using `Shader::sampled`. The graph preserves values above 1.0. Output color management and display tone mapping remain host responsibilities.

## Raster alpha conversion

Decoded straight RGBA is converted to premultiplied RGBA in the decoder's buffer. AArch64 with NEON packs eight pixels per operation. Other targets and incomplete blocks use the same rounded integer formula in scalar Rust. Native images of at least 4,194,304 pixels can use up to three extra scoped threads per decode. Thread startup is included in the benchmark. This is a decode-time optimization, not a change to steady-state frame drawing.

```sh
rustc --edition 2024 -O tools/bench-alpha.rs -o target/bench-alpha
target/bench-alpha
```

The microbenchmark verifies output equality, then rotates the scalar baseline, single-thread kernel and automatic path for 10 warm-ups and 60 measured conversions each. Timings omit source restoration, compressed image decoding and GPU upload.

## Streaming and residency

- `DecodedImage::jpeg_preview(prefix)` accepts a complete prefix of a JPEG. It returns a preview after a full progressive scan and a completion flag. Each invocation reparses the prefix, so throttle calls at the source.
- `DecodedImage::avif_with_ffmpeg(bytes, executable)` explicitly runs an installed desktop FFmpeg executable on trusted AVIF bytes. It uses pipe-only input and returns the first image. Regular asset decoding never launches a process.
- `Canvas::cache_image` registers an evictable private image. `Canvas::image` updates its last use. The default pixel budget is 64 MiB. Change it between frames using `set_image_budget`, inspect `cached_image_bytes`, and resolve names again after eviction. Other registrations stay pinned.
- Native `App::run` recreates its canvas after a device-loss notification. For custom resources use `App::run_recoverable` with a repeatable initializer or implement `Scene::restore_gpu`. Initializer failure is reported to the event loop. Browser reinitialization remains separate.

### Retained graph scheduling

A graph caches its most recent output's topologically ordered dependency list. Reusing that output visits only reachable passes. Switching outputs, replacing a pass or changing a layer source or visibility rebuilds the schedule. Each painted texture has a monotonic revision so a shared input rendered through another branch also invalidates older composites. Run `cargo run --release --example layers_bench` for cached scheduling (CPU only) and an opacity edit with GPU completion. This measures offscreen rendering and excludes presentation.

Composite passes skip transparent, empty and off-target layers (including their otherwise unused sources), leaving a two-physical-pixel margin for antialiasing. Updating a layer entirely outside the viewport does not dirty it. Changing scale recomputes visibility. For opaque square-cornered fills, `DisplayList::prune_occluded` checks up to eight later covers in the same clip independently. Call this once after recording at scale 1 or larger.

### Cached compositor damage

After the first full paint, `set_layer` accumulates the old and new visible bounds into one physical damage rectangle per composite texture. Repaint clears only this area to transparent black and replays intersecting layers in painter order. A changed source invalidates its entire destination quad, even when that source itself updated a smaller area. Widely separated edits may therefore approach a full repaint. Replacing a pass, changing scale or loading an image still requests full paint. Treat graph textures as read-only between renders.

## GPU batches for SVG and bitmap icons

Use `paint::Atlas::load(&mut canvas, &[svg_a, svg_b, svg_a])?` outside the
frame loop. Byte-identical inputs share one decoded cell. The public indices
remain 0, 1 and 2. SVG paths are rasterized at intrinsic resolution on the CPU
by resvg. Choose source dimensions for the highest expected display scale.

For a row of rectangular icons, use
`atlas.draw_batch(canvas, &[(0, left), (1, right)], 1.)?` inside the frame.
The batch encodes ordered textured quads in a single triangle command.
Opacity is shared. Split at opacity, clip or transform changes, and use
`atlas.paint` for arbitrary shape fills. Quads have hard geometric edges,
so prefer transparent padding for rotated icons. Call `atlas.release(canvas)`
when done. Run `cargo run --release --locked --example atlas_bench`
to compare 512 sprites on the same device, atlas and grid.

## Ordered shader chains

Use `Shader::render_chain(gpu, &[(&first, &intermediate, params_a), (&second, &output, params_b)])?` with the second pass created by `Shader::sampled` on the intermediate texture. All passes are validated before any uniform writes and share a single submission. Each stage needs its own shader object because uniforms are updated through the queue. Reuse a target after the last pass reading it. A shader cannot read its own output. See [material_bench](../examples/material_bench.rs).

## Inspect instance uploads

After a frame, `Canvas::instance_upload_bytes()` gives the bytes written to box vertex buffers for that frame. `Canvas::batch_stats().uploaded_instances` counts each touched instance once per draw even when both streams changed. The counters exclude uniforms, textures, vector rendering and backend-internal copies. For a standalone `canto_render::Boxes`, read `last_upload_bytes()` after each draw.

Each input remains 18 native-endian float words. The GPU allocation stores 64 bytes of shape and paint followed by a separate 8-byte center stream per instance. Moving an unchanged box can update only its center. A count change relocates the centers, so their next upload covers the full run. Each stream can split around a stable middle. Complete updates normally share one staging allocation. See [the measured tradeoffs](../comparisons/render/README.md#box-upload-traffic).

## Sparse retained boxes

For an eligible group with at least 64 box leaves and up to four dynamic children, Canto can retain the whole run in draw order. On a hit it prepares only those dynamic slots. Position and appearance are compared separately. The reused count excludes slots that received data. A depth-sorted group, sticky child or incompatible paint can prevent this path. Changing the revision, scale, target size or format requires a matching cache entry or a rebuild.

Standalone renderers can call `Boxes::patch` after selecting a keyed run. Use strictly increasing, in-range indices. On a miss, push every instance and stage the watched slots as well to initialize their comparison values. On a hit, stage the current watched values and draw with reuse enabled. A slot omitted on a hit keeps its last GPU contents. Change the key if the order or any unwatched content changes. Submit each draw before the next update. See the [paired sparse measurements](../comparisons/render/README.md#sparse-updates-in-a-retained-batch).

## Retained scrolling

A vertical scroll container can skip painting offscreen rows when it has
at least 64 static leaf children with both top and bottom edges in ascending
paint order. Text must be clipped vertically by its own row. Canto keeps a
two-physical-pixel margin and applies the parent scroll translation when a
row is drawn or queried. The complete tree remains available for inspection
and accessibility. All rows still participate in initial layout.

Sticky and fixed rows, outlines, shadows, custom drawing, nested content,
dynamic rows and depth sorting use the ordinary traversal. Rotation or skew
disables range clipping. Direct mutable access to a row restores individual
transforms and disables this optimization until the next layout refresh.
For lists that should avoid allocating every row, use the virtualized list
example. See the [retained scrolling benchmark](../comparisons/render/README.md#scrolling-retained-lists).

## Animated PNG export

`AnimationExport` reuses one GPU texture for a fixed number of frames.
The callback receives a complete RGBA8 target and an absolute time. Clear
the target and render the entire frame using the supplied GPU. Use an
explicit clock such as `Ui::draw_at`. Live wall clocks or live inputs can
produce different exports. Use `Canvas::transparent_frame` for transparency.
The encoder converts premultiplied RGBA to straight alpha.

```rust
use canto_canvas::{AnimationExport,paint::Canvas,ui::Ui,window::Gpu};
fn render(gpu:&Gpu, ui:&mut Ui) -> Result<(),Box<dyn std::error::Error>> {
    let mut canvas=Canvas::new(gpu);
    ui.try_layout(640.,360.)?;
    let clip=AnimationExport { width:640, height:360, frames:60, fps:30 };
    clip.write_new(gpu,"motion.png",|target,time| {
        canvas.frame(gpu,target,1.,|c,_|ui.draw_at(c,time,|_,_|{}));
        Ok(())
    })
}
```

`write_new` refuses to overwrite existing files and attempts to remove
partial output on returned errors. `write_to` accepts a caller-owned sink.
The first frame is complete. Later frames replace the rectangle covering
all changed pixels, including transparent ones. Identical frames reuse
one pixel to preserve their exact delay. This saves encoding work while
still reading back each full frame. Export blocks the calling thread.
See the [paired measurements](../comparisons/render/README.md#animated-png-export).
