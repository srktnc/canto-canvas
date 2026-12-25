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

- `Timeline::key` adds an increasing time in seconds, a numeric value and an outgoing CSS easing. Sample with `sample`, `stagger` or `shared_bounds` for a shared-element transition between logical rectangles. The application chooses the matching elements and coordinates.
- `DragSpring::drag` accepts a logical position and time. After `release`, advance with a target for damped spring motion or `None` for free coasting. The default example keeps interaction physics independent from the paused artwork clock.
- `Morph::new` imports two SVG paths with matching command sequences. Sampling interpolates corresponding Bézier control points. It does not infer path correspondence between arbitrary shapes.
- `LottieTransform::parse` samples one named, unparented 2D layer. Supported channels are position, anchor, scale, rotation and opacity. Constant values, linear, hold and temporal Bézier keys work. Supply the artwork separately. Layer composition, spatial splines, time remapping, expressions, masks, 3D layers and shape imports are outside this subset.
- [The particle shader](../examples/motion/embers.wgsl) evaluates the particle field analytically on the GPU. Its input is the same six-second clock as the SVG morph and imported transform. CSS animation sampling and gesture integration still run on the CPU.

The [timeline API](../src/choreography.rs) and [transform importer](../src/choreography/lottie.rs) each have focused tests. Run `cargo test --lib choreography` and `cargo test --example motion`.
