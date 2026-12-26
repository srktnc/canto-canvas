# Embedding Canto in a wgpu host

Run `cargo run --locked --example host` with a GPU adapter. [The headless example](../examples/host/main.rs) owns the device, queue, target, input and clock. It submits three frames and verifies a simulated button click. No native window or second device is created by Canto.

1. Create a persistent `Canvas::from_wgpu(&device, &queue)` and parse the HUD once. Use a separate canvas for each device.
2. Lay out the UI using the physical texture size divided by the display scale. Pass logical coordinates to `Ui::pointer`. Call `Ui::cancel` when capture is lost. Repeat layout after text or viewport changes.
3. Submit the scene pass with `StoreOp::Store`. For MSAA, resolve into the single-sample destination first.
4. Call `canvas.overlay(&target, scale, |c, _| hud.draw_at(c, elapsed, |_, _| {}))?`. Use a nondecreasing elapsed duration. The canvas submits to the shared queue. The host presents once after the overlay.

The initialized target must belong to the same device. Use a 2D RGBA8 or BGRA8 Unorm render attachment with one layer, mip and sample. Unsupported descriptors and invalid scales return an error before drawing. An opaque UI background still covers the host scene. Render the scene anew before each overlay to avoid accumulating translucent pixels.

This path accepts wgpu 31 textures. See [SDL3, GLFW and Bevy examples](../integrations/README.md). Raw Vulkan handles and foreign queues require separate interop.
