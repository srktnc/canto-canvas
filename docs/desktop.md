# Canto Launch and native materials

![Canto Launch with the built-in demo catalog](launcher.png)

From the checkout, build the interactive examples together so Launch can find their executables. Linux builds with audio require ALSA development files, for example `libasound2-dev` on Ubuntu.

```sh
cargo build --locked --release --features desktop,code,audio --bins --examples
cargo run --release --features desktop --example launcher
```

Start typing to filter. Use Up and Down to select, Enter to launch, and Escape to dismiss. Drag the footer to move the window. It snaps to nearby display edges after the drag. Canto Launch enumerates installed apps from fixed, platform-specific locations plus adjacent built examples. Matching happens locally. It passes a selected file path to the platform launcher or starts an adjacent demo directly. Run binaries from trusted directories.

- Add `-- --hotkey` to enable **Control + Shift + Space** for the lifetime of the process. With this option, Escape hides the window and the shortcut recalls it. The close button exits and unregisters the shortcut. Availability depends on the window system and whether another application has registered the chord.
- Add `-- --blur` for the blur material. On compatible macOS versions the default requests Liquid Glass and falls back to Vibrancy. Windows maps glass to Acrylic. Linux requests compositor blur, where available.
- Run `cargo run --release --features desktop --example floating -- --glass --pass-through` to try the floating palette. At 100% transparency the central strip passes clicks through on macOS and Windows. The header and slider stay interactive. Use one of `--blur`, `--glass`, `--acrylic` or `--mica`. Acrylic and Mica require a compatible Windows host.
- A screenshot from `--snapshot FILE.png` renders only the GPU UI and built-in app names. It excludes the system desktop and OS material.

## Integrate a panel

```xml
<Window title="Palette" width="620" height="428" radius="22"
        transparent="true" always-on-top="true" decorations="false"
        resizable="false" shadow="true" backdrop="glass">
    <Canvas id="results"/>
</Window>
```

Use `panel::Panel::from_ui(xml)` and pass the resulting attributes to `window::run_windows`. Apply the selected backdrop in `Scene::mounted`. Use `Canvas::transparent_frame` to preserve surface alpha. The [launcher](../examples/launcher/main.rs) demonstrates opening and closing transitions, positioning and the optional global shortcut.

Native effects apply to the entire window. The CSS `backdrop-filter` samples content inside a render target. Native glass, system-wide shortcuts, pointer placement and click-through support depend on the compositor. Mixed-scale monitor configurations and Wayland restrictions need host-specific verification.

## Wave Deck

![Wave Deck’s local player](wave-deck.png)

```sh
cargo run --release --features audio --example player
```

Select local audio or drag in a file. Playback starts paused. Press Space to play and use the Left and Right keys to change tracks. The seek and volume sliders control the local player. MP3, Ogg Vorbis, FLAC, WAV and AAC in MP4 containers depend on decoder and device support. Seeking requires a track with a known duration.

The moving cover uses a procedural WGSL shader. Its time follows the player position. Playback icons share a GPU atlas. No music is bundled or fetched.

## Native presentation probe

Run `cargo run --locked --example window_probe` on a desktop with a GPU adapter. The example creates one native 400×240 logical window, renders two frames, probes button hit testing in logical coordinates and exits. It prints the actual physical size, format and scale. The mixed-monitor unit tests also exercise 125% and 150% placement. On Windows check the probe on each monitor and compare the logged scale to the display settings. Synthetic clicks do not exercise an OS mouse driver.
