# Windowed engine examples

Each sample has its own Cargo workspace and uses [the same presentation code](host/src/lib.rs) and [Canto HUD](../examples/host/hud.ui). Run from the checkout root with a desktop display and a GPU supporting an RGBA8 or BGRA8 Unorm swapchain.

```sh
export CARGO_TARGET_DIR="$PWD/target/integrations"
cargo run --manifest-path integrations/sdl3/Cargo.toml
cargo run --manifest-path integrations/glfw/Cargo.toml
cargo run --manifest-path integrations/bevy/Cargo.toml
```

SDL3 needs the native SDL3 library discoverable through pkg-config. GLFW uses the crate's prebuilt library option where available. On Linux, install X11 development headers and the native build tools required by GLFW. These examples were exercised on macOS.

**Play** toggles the animated background. All three windows forward pointer input, cancel the active press on focus loss, and track window size, physical framebuffer size and display scale separately. The host configures its surface, submits scene commands, draws the Canto overlay and presents once. See [embedding](../docs/embedding.md) for the render target contract.

The Bevy example uses Bevy 0.20 ECS, input and Winit with its own wgpu 31 presenter on the main thread. Bevy's built-in renderer uses wgpu 30. This example leaves that renderer disabled and does not share Bevy render textures.

## GLFW model viewer

![Selected glTF face with local axis handles](glfw/selected.png)

On macOS, run `python3 tools/macos-bundles.py --viewport` to create `target/Canto Viewport.app`. Drop a trusted local glTF or GLB file on the window to replace the model. A successful load clears the in-memory pose history.

The default octahedron requires no assets. To inspect a trusted local glTF or GLB file, supply its path after `--`.

```sh
cargo run --manifest-path integrations/glfw/Cargo.toml -- integrations/glfw/tetrahedron.gltf
```

Right-drag to orbit, scroll to zoom, and left-click to highlight the nearest triangle. Click empty space to clear the selection. **Play** advances the selected clip or spins the camera when no clip is available. Select a face to reveal local X, Y and Z handles. Each mesh node has an independent pose. Moving, rotating or scaling a parent also transforms its descendants. Changes last for the session and never rewrite the original glTF file.

| Tool | Gesture |
| --- | --- |
| **[** / **]** | Cycle through scene nodes in preorder, including parents without geometry. |
| **W** Move | Drag a colored handle along the projected axis. |
| **E** Rotate | Drag across the axis. The top readout shows XYZ Euler angles in degrees. |
| **R** Scale | Drag along an axis to resize it between 0.05× and 20×. |
| **Z** / **Y** | Undo or redo a completed gesture. Each node keeps up to 100 changes. |
| **F** | Reset the active node’s manual offset. |
| **Esc** | Cancel a drag, or exit when idle. |

![Two instances of the same mesh with the left node selected](glfw/assembly.png)

Try `cargo run --manifest-path integrations/glfw/Cargo.toml -- integrations/glfw/assembly.gltf`.
Select Left or Right to edit one instance. Use the bracket keys to select
Assembly and move both. The macOS bundle includes this file in Contents/Resources.
Position values are offsets along the imported axes in normalized scene units.
Rotation and scale are relative to the imported pose. Collapsed source axes
use a scene-aligned frame at the imported pivot. A fresh load starts a new
history. The importer limits hierarchy depth to 128 and node count to 65,536.
See the [paired rendering results](../comparisons/render/README.md#glfw-scene-nodes).

The toolbar also selects the active tool. Camera movement pauses during a drag. An axis nearly aligned with the camera can be hidden. Orbit to separate the handles. Focus loss and framebuffer changes cancel a drag.

The viewer centers the default scene, applies node transforms, and draws triangle meshes in a depth-tested WGSL pass. It uses flat shading and a height gradient for primitives without a material. Opaque scenes with rigid geometry use CPU ray picking. Scenes with skinning, morph targets or transparency use visible triangle IDs. External buffer references are resolved from the model's directory.

### Skinning and local animation

![Reed one second into the Breeze clip](glfw/reed.png)

Run `cargo run --manifest-path integrations/glfw/Cargo.toml -- integrations/glfw/reed.glb`.
The generated [Reed fixture](glfw/reed.py) contains 3,840 triangles, three
joints, smooth vertex weights and two four-second clips. Play and pause
with the HUD button. Press **N** while playing to crossfade into the next
clip over 350 ms. The amber line below the time bar shows transition
progress. Both timelines advance. Another switch during the fade starts
from the current blended pose. Pausing holds that pose. Pressing **N**
while paused starts the next clip at time zero without a fade.
Click the time bar to seek. When paused, **comma** and **period** step by
1/60 second. Seeking or stepping ends the fade at the target time. Use **[** and **]** to select joints and edit them with the
ordinary handles. Dragging pauses advancement. Manual offsets persist across
clip changes. The mesh node's own edit acts on the final skinned surface.

The importer reads translation, rotation and scale tracks with STEP, LINEAR
and CUBICSPLINE interpolation. It supports up to eight influences per vertex
in JOINTS_0/WEIGHTS_0 and JOINTS_1/WEIGHTS_1. Weights are normalized.
The viewer samples local poses on the CPU, combines them in scene order and
applies inverse bind matrices. The GPU blends the resulting joint transforms.
An unchanged pose skips the palette upload. The skin vertex stream uses
64 bytes per expanded vertex, including rigid vertices in a mixed scene.
Both the influence stream and the joint palette are limited to 128 MiB each.

Transitions interpolate local translations and scales linearly and rotations
along the shortest quaternion arc, with a smoothstep weight. Missing channels
use the imported rest pose. Manual offsets apply after blending. See the
[transition measurements](../comparisons/render/README.md#clip-transitions).
Layered blending is not available. Joints must belong to the selected scene.
Transparent sorting uses the primitive's original centroid and can be
inaccurate during large deformations. See [measurements](../comparisons/render/README.md#glfw-skeletal-animation).

### Export a clip

```sh
cargo run --release --locked --manifest-path integrations/glfw/Cargo.toml -- --export integrations/glfw/bloom.glb target/bloom.png --clip 0 --camera 0.18,0.1,2.4 --fps 30 --size 960x540
```

This writes a looping animated PNG using the viewer renderer without a window
or HUD. Supply a new output path. The zero-based clip index defaults to 0
and counts supported clips in file order. The default camera is 0.4,0.25,3
(yaw and pitch in radians, distance in normalized scene units). Pitch must
be in [-1.5,1.5] and distance in [1.2,12]. Output defaults to 960 × 540
at 30 fps. The frame count is the clip duration times fps rounded up.
The endpoint is excluded. Choose 1–240 fps and up to 36,000 frames.
This is a rendered preview of the selected file clip. It does not serialize
in-memory edits or author new glTF animation tracks.

To verify the CLI on the same device, generate a fresh preview and check
it against the exact corresponding frame of a 25 fps export. The Python
check requires Pillow and takes the built executable and reference paths.

```sh
CANTO_BLOOM_PREVIEW="$PWD/target/check.png" cargo test --release --manifest-path integrations/glfw/Cargo.toml bloom_preview -- --ignored
python3 tools/check-clip-export.py "$CARGO_TARGET_DIR/release/canto-glfw" target/check.png
```

### Morph targets

![Two instances with independent weights, one with joints](glfw/bloom.png)

Run `cargo run --manifest-path integrations/glfw/Cargo.toml -- integrations/glfw/bloom.glb`.
Start playback, then press **N** to blend between Petals and Pulse.
The left instance combines shape changes with three animated joints.
The right instance uses the same mesh with independent weights. Open
`bud.glb` to see static defaults without a skeleton. The [generator](glfw/bloom.py)
creates both assets and rebuilds the shared Reed fixture.

Node weights override mesh weights. Missing weights default to zero.
The player samples STEP, LINEAR and CUBICSPLINE weight tracks and blends
weights with the same clock as the local pose. The vertex shader applies
position, normal and tangent displacements before skinning. The current
triangle ID drives selection even when the silhouette changes. Base normals
are used when normal displacements are absent. Morphing does not recompute
surface normals from adjacent faces.

The delta stream is limited to 128 MiB. The viewer uses the default shape
to frame the camera, so large changes may require zooming out. Deltas are
shared by indexed triangles within each instance. See [memory and timing
comparisons](../comparisons/render/README.md#glfw-morph-targets).

### Base colors and textures

![UV quadrants on the left, selected coral triangle on the right](glfw/swatches.png)

Run `cargo run --manifest-path integrations/glfw/Cargo.toml -- integrations/glfw/swatches.gltf`.
The left panel uses TEXCOORD_1 to sample an embedded image. The right
panel uses a solid baseColorFactor. Orange marks the selected face.
The macOS bundle contains this fixture in Contents/Resources.

The loader accepts 8-bit base-color images supported by the glTF importer
including PNG and JPEG, via data URIs, relative files or GLB buffer views.
Use trusted files. The size check runs after decoding and allows up to
8,192 pixels per axis and 16,777,216 pixels in total per image.
Repeated image references share a GPU texture. Each material uses its
chosen UV set, S/T wrapping and minification and magnification filters.
Color sampling decodes sRGB before multiplication by the linear factor
and flat lighting. The result is encoded for the host's UNORM target.

Vertex colors and texture transform extensions are not implemented. Missing requested UV sets
fail the load. Drop failures keep the previous scene. See [measurements](../comparisons/render/README.md#glfw-materials).

### Metallic and rough surfaces

![Copper and ceramic samples with different roughness, normal and metallic maps](glfw/finishes.png)

Run `cargo run --manifest-path integrations/glfw/Cargo.toml -- integrations/glfw/finishes.glb`.
Press **P** to switch between Simple and Studio. Zoom with the wheel and
right-drag to orbit. The top row uses progressively rougher copper.
The lower row compares glazed ceramic, a normal map and a checkered
metallic-roughness texture. The example is generated by
[finishes.py](glfw/finishes.py) using only the Python standard library.

Studio activates on load when a material uses a normal or metallic-roughness
map, or has a non-default metallic or roughness factor. Otherwise material
scenes start in Simple mode. Primitives without materials retain a height tint.
The Studio shader uses GGX, correlated Smith visibility, Schlick Fresnel,
two directional lights and an analytic studio reflection. It uses a simple
radiance compression curve. This is a material preview with fixed lighting.
It does not load HDR environments, model indirect lighting or cast shadows.

Base color uses sRGB. Normal maps and metallic-roughness maps are sampled as
linear data, including during mip generation. Roughness comes from green,
metalness from blue. Each map can select its own TEXCOORD set and sampler.
Authored normals are transformed by the inverse transpose and normalized.
Missing normals use the triangle normal. Normal maps use authored tangents
when available or a derivative-based frame otherwise. Degenerate UV frames
skip the perturbation. The derivative fallback can differ at seams from a
baked tangent basis. See [measured frame costs](../comparisons/render/README.md#glfw-surface-shading).

### Alpha masking and blending

![Cutout over two translucent panes](glfw/transparency.png)

Run `cargo run --manifest-path integrations/glfw/Cargo.toml -- integrations/glfw/transparency.gltf`.
Click inside the green frame to select the pane behind the opening. Click the
green edge to select the mask. Right-drag to view the assembly from behind.
The invisible pane never captures a click. The yellow piece uses OPAQUE
with zero base alpha to check that the material mode takes precedence.

OPAQUE ignores alpha. MASK multiplies texture and factor alpha and discards
fragments below alphaCutoff (default 0.5). Both write depth. BLEND runs
after them with depth testing and no depth writes. The viewer orders blended
primitives back to front by transformed centroid, with source order breaking
ties. Intersecting surfaces or self-overlap inside a primitive can sort
incorrectly. Compositing uses the existing display-encoded UNORM target.

For scenes using MASK or BLEND, a four-byte-per-pixel R32Uint attachment
tracks the last contributing triangle at each pixel. A click reads one
physical pixel synchronously, including the same texture filtering and
discard decisions as the visible frame. A nonzero blended fragment can
capture the click. The extra attachment is recreated on resize. See
[rendering and click costs](../comparisons/render/README.md#glfw-transparency).

### Mip filtering

![Base level on the left and trilinear filtering on the right](glfw/filtering.png)

Run `cargo run --manifest-path integrations/glfw/Cargo.toml -- integrations/glfw/filtering.gltf`.
Both panels tile the same 32 × 32 image. Orbit or zoom to inspect the
difference. The left material requests linear filtering at level zero. The
right requests linear filtering within and between mip levels. A shared
image receives one mip chain if any sampler requests one. Non-mip samplers
clamp to level zero even when a chain exists. An omitted minification
filter defaults to single-level linear sampling.

Levels are built at load time. Power-of-two images up to 128 × 128 use
the CPU. Other sizes use a shared GPU pipeline for that import. Both paths
average RGB in linear light. Odd dimensions use area-weighted coverage
so that the last row and column contribute. Alpha is averaged separately.
See [setup cost and frame measurements](../comparisons/render/README.md#glfw-mip-filtering).

Run `python3 tools/check-viewport-materials.py` after building the macOS
bundle to exercise the three file variants and the missing UV case.
On other native desktops, supply the GLFW executable path as the first argument.


## Checks

```sh
cargo test --locked --manifest-path integrations/glfw/Cargo.toml -- --include-ignored
for host in sdl3 glfw bevy; do
    CANTO_SMOKE=1 cargo run --manifest-path "integrations/$host/Cargo.toml" || exit 1
done
```

The smoke mode opens a real window, checks cancellation and a simulated HUD click through the host's coordinate conversion, renders a frame, waits for GPU completion and exits. Physical mouse input and live display changes require interactive testing.

Use Tab to focus the HUD button and Enter or Space to activate it. SDL3, GLFW and Bevy forward non-repeating key presses to the same Events dispatcher as pointer input. From a graphical desktop, run `python3 tools/check-hosts.py` for a one-frame smoke check of each host. Each executable exercises pointer cancellation, activation and keyboard dispatch before presentation, with a 35-second host timeout. This checks the common HUD on a real surface with synthetic inputs. It does not emulate hardware key presses.
