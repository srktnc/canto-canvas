# Canto Canvas CSS support

This reference covers styles applied to XML elements in a Canto `.ui` document. It describes the accepted subset and its runtime limits. A property name alone does not imply browser compatibility. The original implementation at `01077df` accepted 20 property names. The [smoke catalog](tests/css_coverage.rs) now covers 152 standard property names and the Canto `layout-transition` extension through parsing and layout. It does not verify every value or rendered pixel.

## 1. Rules and values

[Tokenizer and selectors](src/css.rs) · [Cascade](src/style.rs) · [Values](src/values.rs)

| Feature | Supported syntax and limits |
| --- | --- |
| Selectors | Tag, `*`, `.class`, `#id`, compound selectors, comma lists, descendants, `>`, `+`, `~`. Attribute presence and `=`, `~=`, `^=`, `$=`, `*=`. Tag names match the XML spelling. |
| Structural states | `:root`, `:empty`, `:first-child`, `:last-child`, `:only-child`, `:nth-child(An+B)`, `:disabled`, `:enabled`. Structural matching uses the parsed document. |
| Interactive states | One of `:hover`, `:focus`, `:checked`, `:active` on the target. They override animatable values in that order. Hover, focus and press are driven by pointer events on enabled buttons and sliders. Rust controls the checked flag. |
| Cascade | Specificity, source order and `!important` within the supported rules. Inherited text styles and custom properties. No pseudo-elements, cascade layers or full set of CSS-wide keywords. |
| Variables and math | `--name`, `var(--name, fallback)`, `calc()`, `min()`, `max()`, `clamp()`. Length math resolves percentages against a property-dependent reference. Keep whitespace around binary `+` and `-`. |
| Lengths and colors | `px`, `%`, `em`, `rem`, `vw`, `vh`, `vmin`, `vmax` where the property accepts the resolved unit. Layout also accepts unitless pixel lengths. Colors use the Rust `color` parser including hex, named, RGB, HSL and OKLCH, converted to 8-bit sRGB for painting. |

Canto uses `cssparser` for tokenization. Invalid syntax and unsupported matched declarations can return errors from `Ui::parse` or `Ui::try_layout`. Validate responsive styles at each target size. Unmatched declarations may only be checked when their rules become active.

## 2. Layout

[Layout values](src/layout.rs) · [Measurement and hit testing](src/ui.rs)

- Containers default to flex columns with `flex-shrink: 0`. Supported `display` modes include flex, grid, block and none. `box-sizing` and `direction` pass through to Taffy.
- Use `width`, `height`, their min/max forms and `aspect-ratio`. Dimensions accept lengths, percentages and selected intrinsic sizes such as `min-content` and `max-content`. The root fills the viewport.
- `margin`, `padding` and `inset` accept one to four values. Physical sides and horizontal-writing logical edges are supported. For margin, padding and inset use `-inline`, `-block`, and their `-start` and `-end` longhands. Inline edges follow inherited LTR or RTL direction. Use `position: relative` to contain absolutely positioned children. `z-index` orders siblings. Full browser stacking contexts are outside this subset.
- Flex properties include `flex`, `flex-flow`, `flex-direction`, `flex-wrap`, `flex-grow`, `flex-shrink` and `flex-basis`. Both flex and grid accept `gap`, `row-gap`, `column-gap` and `align-*`, `justify-*`, `place-*` for items, content and self where applicable.
- Grid supports `grid-template-columns`, `grid-template-rows`, quoted `grid-template-areas`, auto tracks, `grid-auto-flow`, `grid-column`, `grid-row`, their start/end longhands and `grid-area`. One track-list example is `repeat(3, minmax(0, 1fr))`.
- `overflow`, `overflow-x` and `overflow-y` accept visible, clip, hidden, scroll and auto. Taffy uses scroll sizing for auto. Use `Ui::scroll` to route deltas to a container and bubble past its limits. Sticky insets clamp to the direct parent. Fixed children ignore their direct parent’s scroll displacement. Nested behavior is limited. There are no native scrollbars.

## 3. Paint and assets

[Color studies](examples/visual/gallery.css) uses [the visual renderer](src/visual.rs) to draw all three posters.

![Three CSS compositions showing glass, masked gradients and blended layers](docs/color-studies.png)

| Feature | Supported syntax and limits |
| --- | --- |
| Fills | `background-color`, solid `background` and comma-separated `background` or `background-image` layers. The first layer paints on top. |
| Gradients | Linear, radial, conic and repeating variants. Linear accepts directions and angles. Radial accepts circle or ellipse. Conic accepts `from` angles. Use `at` for centers, percentages or lengths for stops, angles for conic stops. Very dense repeats have a bounded stop budget. |
| Images | Register PNG or SVG bytes with `Canvas::load_image("mark", bytes)`, then use `url("mark")` or `<Image src="mark"/>`. No implicit filesystem or network loading. `object-fit` supports fill, contain, cover, none and scale-down. `background-size` includes contain, cover, auto and 100% 100%. `object-position` and `background-position` support one or two keywords, lengths or percentages. No image tiling. |
| Borders | `border`, individual sides, width/style/color shorthands and side longhands. Solid, dashed, dotted, double, none and hidden. A standalone border color keeps the original paint-only 1 px edge. `border-radius` accepts one to four circular radii or individual corners. Percentages use the shorter dimension. |
| Shadows | Multiple `box-shadow` layers with optional spread and inset. Their softness is approximated with box gradients. `text-shadow` accepts offsets, blur and color. |

## 4. Text

[Typography](src/typography.rs) shares font measurement and drawing. Use `Ui::set_text` when changed text should trigger layout.

- `font-family` accepts fallback lists. Inter and DM Serif Display are bundled. Register additional faces with `Ui::register_font`. Glyph coverage, including emoji, depends on the loaded fonts.
- `font-size`, numeric or normal/bold `font-weight`, normal/italic `font-style`, `font-variation-settings`, `color`, `letter-spacing`, `line-height` and left/center/right `text-align`.
- `white-space` controls wrapping for normal, pre-wrap, pre and nowrap. `overflow-wrap` accepts normal, anywhere or break-word. `text-overflow` accepts clip or ellipsis. Truncation respects grapheme boundaries.
- `text-decoration` and `text-decoration-line` accept underline, overline, line-through and none. `user-select` accepts auto, text and none. Drag selection and `Ui::selected_text` cover one element at a time.

## 5. GPU effects

[Compositing](src/visual/effects.rs) uses FemtoVG layers on wgpu.

| Feature | Supported syntax and limits |
| --- | --- |
| Group effects | `opacity` fades the subtree. `filter` accepts chains of blur, brightness, contrast, saturate, hue-rotate, grayscale, sepia, invert, opacity and drop-shadow functions. |
| Glass | `backdrop-filter: blur(12px)` requires readable output and no ancestor layer capture. Without a readable backdrop, the foreground still paints. |
| Clipping and masks | `clip-path` accepts inset with optional round, circle, ellipse and polygon. `mask-image` or `mask` accepts one registered image URL. `mask-mode` selects alpha or luminance. Mask placement assumes axis-aligned geometry. Clip shapes and masks are visual effects, not custom hit regions. |
| Blending | Use `isolation: isolate` on the parent to give `mix-blend-mode` a readable backdrop. Modes include multiply, screen, overlay, darken, lighten, color-dodge, color-burn, hard-light, soft-light, difference, exclusion, hue, saturation, color, luminosity and plus-lighter. |
| WGSL | Rust can bind a [shader output](src/shader.rs) as a named image for CSS. See the [shader example](examples/shader). CSS does not execute shader source directly. |

## 6. Motion

[Timing](src/motion/timing.rs) · [Transforms](src/motion/transform.rs) · [Keyframes](src/keyframes.rs)

- Animate `opacity`, solid `background` or `background-color`, `transform` and `offset-distance`. `transition` takes comma-separated property, duration, easing and optional delay entries. `all` targets these properties. Times use ms or s.
- `@keyframes` accepts from, to and percentage stops. `animation` starts one or more named tracks with positive durations. Set duration, delay, timing-function, direction, fill-mode, iteration-count and play-state longhands after the shorthand. Iteration counts are positive integers or infinite.
- Easing includes linear, ease, ease-in, ease-out, ease-in-out, cubic-bezier, steps, step-start and step-end. Canto adds `spring(mass, stiffness, damping)` and `layout-transition` for animated position and size changes.
- 2D transforms include translate, rotate, scale, skew and matrix, with `transform-origin`. `offset-path: path("M0 0 L100 50")` accepts a single continuous SVG subpath and aligns to its tangent. Use pixels or percentages for `offset-distance`. A [ProjectedScene root](examples/shader/plane.css) supports perspective(), translateZ(), rotateY() and rotateX() in that order. Render to a `ProjectedPlane`, sample `Ui::projection(scale)` and render the plane to the target. This projects one centered surface. Nested 3D scenes, 3D state selectors and inverse pointer mapping on the tilted surface are unsupported.
- Set `animation-timeline: scroll()` after the animation shorthand to use ancestor scroll progress. Vertical progress takes priority when both axes scroll. Use `auto` for the clock.

## 7. Responsive rules and inspection

- `@media` and `@container` accept parenthesized min/max width and height queries in pixels, joined with `and`. Container queries use the immediate parent's content size in a second layout pass. There is no named container lookup. Use `Ui::set_dark` with `(prefers-color-scheme: dark)` or light.
- `Ui::inspect_at` returns the element index at a point. `Ui::computed` exposes resolved declarations, not a full browser CSSOM. `Ui::motion_info` reports opacity and translation. `Ui::draw_at` renders at supplied elapsed times for deterministic checks.

Motion Studio handles wheel events. Press **I** or **F1** for the [inspector](src/inspector.rs), **T** to change color scheme and **R** to replay keyframes. The inspector samples CPU times and does not measure GPU completion.

Use `cargo run -- --live` for file reloading. [LiveView](src/live.rs) checks the two files from the window loop, validates a replacement, then swaps trees. Studio retains the Rust model. Focus, selection and animation clocks belong to the replaced tree. An invalid save leaves the existing view on screen.

## Verification

Run `cargo test --test css_coverage -- --nocapture` for the count. Run `cargo test --all-targets` to exercise the implementation. Test names below are useful filters for narrower runs. GPU snapshots need a compatible device.

| Area | Checks |
| --- | --- |
| Rules and responsive layout | `cascade_variables_math_and_structural_selectors`, `responsive_style_and_text_measurement` |
| Flex and grid | `physical_edges_and_longhand_overrides`, `flex_wrap_uses_correct_row_and_column_gaps`, `named_areas_and_repeated_tracks`, `scroll_hit_testing_clipping_sticky_and_timeline` |
| Paint and effects | `stops_and_directions`, `widths_and_radii`, `shadow_layers_and_assets`, `chain_order_and_validation`, `shape_validation` |
| Text | `dynamic_family_fallback_and_measurement`, `wrap_preserves_graphemes_and_hard_breaks`, `selection_respects_graphemes_and_ellipsis` |
| Motion | `combine_animations_and_pause_one`, `arc_length_interpolation`, `layout_motion_interpolates_position_and_size` |
| GPU preview | `cargo run --example visual -- target/color-studies.png` |
