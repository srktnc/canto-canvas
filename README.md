# Canto Canvas

A small native Rust UI engine with XML-style `.ui` files, CSS styling and custom vector drawing. Motion Studio is the first interactive example. It runs directly on wgpu with no browser, WebView or JavaScript runtime.

![Motion Studio showing the Silk Wave preset and a live parameter inspector](docs/motion-studio.png)

## Run Motion Studio

Use a current stable Rust toolchain and a desktop with a wgpu-compatible graphics device. Tested on Apple silicon macOS.

```sh
cargo run --locked
```

Switch between Wave, Orbit and Bloom. Pick a palette or use Shuffle, then adjust speed, amplitude and line count. Drag the timeline to scrub, press Space to pause or resume, and use the loop icon to switch between repeating and stopping at 12 seconds. Reset restores the initial scene. Press **R** to replay the CSS entrance without changing the artwork. This works while playback is paused.

## Follow the engine from the first frame

| Command | What it shows |
| --- | --- |
| `cargo run --example clear` | Window creation, resize handling and a wgpu render pass |
| `cargo run --example paint` | A gradient and text drawn with FemtoVG |
| `cargo run --example layout` | A small [.ui file](examples/layout/view.ui) and its [stylesheet](examples/layout/style.css) |
| `cargo run -- --snapshot target/bloom.png bloom` | Offscreen GPU rendering to PNG. Available forms are wave, orbit and bloom. |

The engine lives in [src](src). The demo combines a [view](demo/studio.ui), [styles](demo/studio.css), [Rust event handlers](demo/main.rs) and [procedural animation](demo/art.rs). The demo embeds the two text files with `include_str!` and parses them on startup. Rebuild after editing them.

## CSS motion

The logo, inspector and transport bar in [studio.css](demo/studio.css) use the same animation clock. For example, this rule moves a panel and fades its entire subtree as a group.

```css
#inspector { animation: enter 760ms ease-out; }
@keyframes enter {
    from { transform: translateX(100px); opacity: 0; }
    75%  { transform: translateX(-4px); opacity: 1; }
    to   { transform: none; }
}

Button { transition: transform 160ms ease-out, background 180ms linear; }
Button:hover { transform: translateY(-2px); }
Button:active { transform: scale(0.95); }
```

- Animate `opacity`, hex `background` and centered 2D `transform`. Use `translateX`, `translateY` or `translate(x, y)` in pixels, uniform `scale`, and `rotate` in degrees. Pointer coordinates follow the transform. Layout boxes stay in place.
- Use a single `animation: name duration [easing] [count] [alternate] [forwards]` per element. Stops accept `from`, percentages and `to`. Counts are positive integers or `infinite`. Omitted endpoints use the underlying style.
- Transitions take a comma-separated list of property, duration and optional easing. Use `all` for all three properties. Durations accept `ms` or `s`. Easing supports `linear`, `ease`, `ease-in`, `ease-out` and `ease-in-out`.
- Call `Ui::draw` with a mutable UI and include `ui.animating()` in `Scene::animating` to keep requesting frames. Call `ui.restart_animations()` and request a redraw to replay. For deterministic rendering use `Ui::draw_at` with elapsed time instead.
- To capture the demo 200 ms after launch, run `cargo run -- --snapshot target/entrance.png wave 200`. Omitting the time shows the settled interface with the preset's original position.

## Current scope

- The UI keeps an element tree and caches Taffy flex layouts until the viewport size changes. Containers default to columns. Text needs explicit space. There is no intrinsic text sizing or wrapping yet.
- Selectors are single tags, classes or IDs. The CSS subset covers pixel sizes, padding, gaps, flex direction and growth, centering, space-between, hex colors, corner radii, one-pixel borders and basic typography. See [the parser](src/style.rs) for exact values. The `:hover`, `:checked` and `:active` states override animated properties in that order.
- Buttons and sliders route pointer actions by ID. Canvas elements call Rust drawing code each frame. The artwork has a separate playback clock. CSS delays, multiple animations per element and hot reload are outside this prototype.

## Check

```sh
cargo fmt --check
cargo test --all-targets
cargo clippy --all-targets -- -D warnings
```

Inter and DM Serif Display are bundled under the SIL Open Font License. See [Inter](fonts/inter.txt) and [DM Serif Display](fonts/dmserifdisplay.txt).
