# Liquid light

![A circular lens displaces a turquoise mesh and points of light](materials.png)

Run `cargo run --example materials` and move the pointer over the scene. Edit [the lens](../crates/graphics/canto-shader/src/liquid.wgsl) while it runs. The example checks for changed source every 400 ms. A failed edit prints the WGSL diagnostic and keeps the last good pipeline. Run `cargo run --example materials -- target/materials.png` for a deterministic frame with a fixed lens position.

## Composing effects

The [example](../examples/materials/main.rs) renders two passes into reusable RGBA8 textures on the same GPU queue.

1. `Shader::new` compiles [MESH](../crates/graphics/canto-shader/src/mesh.wgsl). It interpolates nine moving color controls, adds procedural grain and evaluates two independent particle fields in the fragment shader. Each cell computes its position and brightness from time and a hash. The particles have no persistent simulation state.
2. `Shader::sampled` binds that output as an input for [LIQUID](../crates/graphics/canto-shader/src/liquid.wgsl). A radial displacement bends the source image with separate red and blue offsets. A twelve-tap bright pass adds local bloom. The lens radius uses logical pixels. `frame.controls.x` adjusts displacement and `frame.controls.y` adds to the glow weight.
3. The [stylesheet](../examples/materials/scene.css) uses `background-image: paint(liquid)`. The name resolves to a registered texture. The text is drawn on top and stays sharp.

Write a custom WGSL function returning straight RGBA. The UV origin is at top left. Every shader has access to `frame.resolution`, `frame.scale`, `frame.time`, `frame.pointer` and `frame.controls`. Sampled shaders also receive a linear, clamp-to-edge sampler through `sample_source`.

```wgsl
fn shade(uv: vec2f) -> vec4f {
    let wave = sin(uv.y * 36. + frame.time * 2.);
    return sample_source(uv + vec2f(.01 * wave, 0.));
}
```

Use trusted application code only. CSS cannot read WGSL files or compile shaders. `Shader::reload` replaces the pipeline only after successful validation and preserves its input. Call it on changed source, outside the render pass. The built-in shaders depend on synchronous native pipeline validation.

## Embedded surfaces and frame uploads

Call `shader::viewport(gpu, canvas, "feed", width, height)` once. Draw into this texture with your 3D renderer, or call `shader::upload_rgba(gpu, &texture, frame_bytes)` for each decoded video frame. Supply tightly packed, top-to-bottom RGBA8 rows matching the texture. Video decoding, timing, depth attachments and camera control belong to the application. The texture can be sampled directly by CSS with `paint(feed)`, by an Image element or through a material. Keep the input and output of a sampled pass distinct. Use the same device for all resources.

## Plane projection

Use `perspective` on a parent to project its children. Set `transform-style: preserve-3d` to sort siblings by depth within each z-index. In this example, the card moves toward the camera while its rotations shorten the projected axes.

```css
Stage { perspective: 720px; perspective-origin: center; transform-style: preserve-3d; }
Card { transform: translateZ(80px) rotateY(25deg) rotateX(8deg); backface-visibility: hidden; }
```

Nested planes use an affine projection at each element’s transform origin. Drawing and hit testing share that approximation. Each level flattens before its parent transform. Intersecting geometry has no depth buffer. For perspective-correct sampling of the entire UI, use the [ProjectedScene example](../examples/shader/main.rs) with `cargo run --example shader -- --plane`. For this full-surface pass, call `camera.unproject([width, height], [x, y])` with physical pixels and the camera used for the last draw. Divide the returned coordinates by the display scale for UI input. Outside or edge-on planes return `None`.

## Depth-tested native viewport

![Basalt, a depth-tested field of columns](basalt.png)

Run `cargo run --locked --example viewport3d` and drag to orbit. Supply a PNG path to capture a deterministic frame. The [example](../examples/viewport3d/main.rs) draws 81 instances of a 12-triangle mesh in one native render pass.

```xml
<Viewport3D id="stage" src="basalt" aria-label="Basalt column study"/>
```

1. Give the element dimensions or flex space. Register its source once with `shader::Viewport3D::new(gpu, canvas, "basalt", [width, height])`. The name belongs to this canvas. Use the same GPU and canvas throughout its lifetime.
2. Call `resize` between frames with physical pixels derived from the laid-out bounds and scale. Existing attachments survive a rejected size. The color texture is single-sample RGBA8, limited to 16,777,216 pixels and the device's dimensions. Rebind external samplers when the call returns true.
3. Create your pipeline with `Viewport3D::FORMAT` and `Viewport3D::DEPTH`. The pass clears depth to 1 and discards it on completion. Supply a less-than depth comparison and enable depth writes for opaque geometry.
4. Record into `stage.pass(&mut encoder, clear_color)` and submit before drawing the UI. Use `texture()` to sample the color output elsewhere. For a native screenshot, `read_rgba` waits for completion.
5. Call `release` when retiring the surface on a long-lived canvas. Recreate it on device loss.

The host provides meshes, camera, picking and event handling. The UI composites the result as a texture. It does not sort external geometry or share a depth buffer between different viewport elements.
