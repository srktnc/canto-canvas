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

The default octahedron requires no assets. To inspect a trusted local glTF or GLB file, supply its path after `--`.

```sh
cargo run --manifest-path integrations/glfw/Cargo.toml -- integrations/glfw/tetrahedron.gltf
```

Right-drag to orbit, scroll to zoom, and left-click to highlight the nearest triangle. Click empty space to clear the selection. **Play** also spins the camera. The viewer centers the default scene, applies node transforms, and draws static triangle meshes in a depth-tested WGSL pass. It uses flat shading and a height gradient. Materials, textures, animation, skinning and other primitive modes are outside this sample. Picking tests each triangle on the CPU. External buffer references are resolved from the model's directory.

## Checks

```sh
cargo test --manifest-path integrations/glfw/Cargo.toml
for host in sdl3 glfw bevy; do
    CANTO_SMOKE=1 cargo run --manifest-path "integrations/$host/Cargo.toml" || exit 1
done
```

The smoke mode opens a real window, checks cancellation and a simulated HUD click through the host's coordinate conversion, renders a frame, waits for GPU completion and exits. Physical mouse input and live display changes require interactive testing.
