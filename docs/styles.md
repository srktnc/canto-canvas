# Styling and choreographing Kinetic Bloom

Run `cargo run --release --example motion` or create a GPU still with `cargo run --example motion -- target/bloom.png`. This native example bundles its fonts, CSS, transform JSON, SVG path data and WGSL.

![Kinetic Bloom timeline editor](kinetic-bloom.png)

Drag and release the flower to test velocity tracking and spring return. Drag a lavender diamond to move an interior key in time. The two diamonds cannot cross. Click the track to scrub, press Space to resume, or use Reset to restore timing. Edits last for the current session.

## Load styles

[The example](../examples/motion/main.rs) uses `Stylesheet::with_resolver` and a byte lookup over known asset names. For trusted local projects the same loader can resolve CSS and fonts relative to the importing file.

```rust
use canto_canvas::stylesheet::Stylesheet;
let sheet = Stylesheet::load("examples/motion/scene.css")?;
let ui = sheet.parse(include_str!("../examples/motion/scene.ui"))?;
```

`@import` accepts quoted paths and `url(...)`. `@font-face` accepts one family and one file per definition. The file loader is for trusted sources and allows relative parent paths. It does not fetch network assets. Plain `Ui::parse` and the build-time compiler never initiate font or stylesheet reads from CSS.

## Compose rules

```css
@layer foundation, cards;
@function --spacing(--n) { result: calc(4px * var(--n)); }
@layer foundation {
    :root { --accent: #ffb98b; }
}
@layer cards {
    Row:has(> Button) {
        padding-inline: --spacing(3);
        & > Button:not([disabled]) {
            background: color-mix(in oklab, var(--accent), white 20%);
        }
    }
}
```

Nesting expands selector lists into concrete branches. The cascade retains the specificity of each expanded branch. Use `:where()` for a zero-specificity default. CSS functions are untyped, have required parameters and return one `result` declaration. The compiler's scoped source transformation has its own limitations. See the [property matrix](../CSS_SUPPORT.md).

## Motion APIs

- `Timeline::key` adds an increasing time in seconds, a numeric value and an outgoing CSS easing. Sample with `sample`, `stagger` or `shared_bounds` for a shared-element transition between logical rectangles. The application chooses the matching elements and coordinates. Use `repeat(seconds, true)` for alternating playback or `blend(&other, seconds, weight)` to crossfade between tracks. The blend weight is clamped to 0–1.
- `DragSpring::drag` accepts a logical position and time. After `release`, advance with a target for damped spring motion or `None` for free coasting. Both modes use closed-form motion over each elapsed interval. Read `velocity()` in logical units per second. The default example keeps interaction physics independent from the paused artwork clock.
- `Morph::new` imports two SVG paths with matching command sequences. Sampling interpolates corresponding Bézier control points. It does not infer path correspondence between arbitrary shapes.
- `LottieTransform::parse` samples one named, unparented 2D layer. Supported channels are position, anchor, scale, rotation and opacity. Constant values, linear, hold and temporal Bézier keys work. Supply the artwork separately. Layer composition, spatial splines, time remapping, expressions, masks, 3D layers and shape imports are outside this subset.
- [The particle shader](../examples/motion/embers.wgsl) evaluates the particle field analytically on the GPU. Its input is the same six-second clock as the SVG morph and imported transform. CSS animation sampling and gesture integration still run on the CPU.

The [timeline API](../crates/ui/canto-ui/src/choreography.rs) and [transform importer](../crates/ui/canto-animation/src/lottie.rs) each have focused tests. Run `cargo test --lib choreography` and `cargo test --example motion`.

## Design tokens and the Aster dashboard

![Aster dashboard in the Glass theme](dashboard.png)

```sh
cargo run --release --example dashboard
cargo run --example dashboard -- target/dashboard-light.png light
```

Aster displays a deterministic, fictional store history. Select a card to chart revenue, order count or weighted order value. The 7D, 30D and 90D buttons select complete comparison periods ending June 30, 2026. Each prior period immediately precedes the current one. Channel shares always refer to all sales. Click a channel row to filter the metrics and plot, then click again to remove that filter.

Hover the line chart for a daily reading or click to pin it. Escape clears the selection. Set goal or G opens a numeric field for daily revenue across all channels. Enter applies the value after validation, Escape cancels and forward Delete clears it. Goals live in the running process. Click the theme button or press T to cycle Glass, Dark, Light and Minimal. Snapshot mode accepts those names in lowercase after the PNG path.

### Use the design system

```rust
use canto_canvas::design::{Theme, Rule, validate};

let theme = Theme::Dark;
let view = theme.parse(
    r#"<Window><Button class="cc-button cc-primary" id="save">Save</Button></Window>"#,
    ":root { --cc-radius: 14px; }",
)?;
validate("125", &[Rule::Required, Rule::Range { min: 1., max: 500. }])?;
```

[Theme](../crates/ui/canto-ui/src/design.rs) builds a named CSS layer. Normal unlayered rules have priority. The [shared stylesheet](../crates/ui/canto-theme/src/design/components.css) uses the following tokens and classes.

| Purpose | Names |
| --- | --- |
| Surfaces | `--cc-ground`, `--cc-panel`, `--cc-raised`, `--cc-edge`, `--cc-shadow` |
| Text and data | `--cc-ink`, `--cc-muted`, `--cc-accent`, `--cc-secondary`, `--cc-positive`, `--cc-negative` |
| Geometry and timing | `--cc-space`, `--cc-radius`, `--cc-control-radius`, `--cc-motion`, `--cc-duration` |
| Containers and labels | `.cc-row`, `.cc-fill`, `.cc-card`, `.cc-heading`, `.cc-subtle` |
| Controls | `.cc-button`, `.cc-primary`, `.cc-slider`, `.cc-input`, `.cc-invalid`, `.cc-error`, `.cc-success` |
| Animation | `.cc-enter` triggers a short fade and slide. Use `Ui::animating` to request additional frames. |

`Theme::palette` gives canvas callbacks the preset colors. A CSS override changes the styled scene and leaves the Rust palette unchanged. The [chart renderer](../examples/dashboard/charts.rs) uses `Icon::draw` and the same preset palette. Form validation checks trimmed input, grapheme counts, finite numeric ranges and basic email structure. It returns the first failing message. Optional blank fields skip the other rules.

`MeshGradient::new` binds a named GPU texture for CSS `url()`. Specify four colors clockwise from the top left and a fifth center color. Call `render` with seconds and a normalized center coordinate before drawing the UI. The WGSL program evaluates a curved interpolation grid with fixed corners and a weighted center. Aster renders its mesh once because the background is static.

Verify with `cargo test --lib design::`, `cargo test --example dashboard` and `cargo test --lib render_vector_paths -- --ignored`. The final check reads GPU pixels and needs an adapter.
