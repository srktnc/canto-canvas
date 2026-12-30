# Canto Canvas CSS support

This reference covers styles applied to XML elements in a Canto `.ui` document. It describes the accepted subset and its runtime limits. A property name alone does not imply browser compatibility. The original implementation at `437c0ca` accepted 20 property names. The [smoke catalog](tests/css_coverage.rs) now covers 346 CSS names including legacy aliases, 42 separately counted CSS Borders Level 4 draft names and one Canto extension (`layout-transition`). It checks representative declarations through parsing and layout. It does not verify every value or rendered pixel.

[CSS conformance cases](tests/css_conformance.rs) assert expected geometry for 18 selector cases, nine cascade cases and eight box or track examples. Six additional scenarios compare retained updates against fresh parses at each of five steps, including viewport changes. [Runtime checks](tests/css_runtime.rs) cover diagnostics and measured work. Run `cargo test --test css_conformance --test css_layout --test css_runtime --test css_coverage` without a GPU. These hand-authored checks cover the documented Canto subset. They do not measure Web Platform Tests coverage.

## 1. Rules and values

[Tokenizer and selectors](crates/ui/canto-ui/src/css.rs) · [Cascade](crates/ui/canto-ui/src/style.rs) · [Values](crates/ui/canto-ui/src/values.rs)

| Feature | Supported syntax and limits |
| --- | --- |
| Selectors | Tag, `*`, `.class`, `#id`, compound selectors, comma lists, descendants, `>`, `+`, `~`. Attribute presence and `=`, `~=`, `^=`, `$=`, `*=`. Tag names match the XML spelling. Nested selectors support implicit descendants, leading combinators and top-level `&`. Logical selectors include `:has()`, `:not()`, `:is()`, and `:where()` including runtime state tests. Attribute comparisons also accept `|=` and the ASCII `i` and `s` flags. |
| Structural states | `:root`, `:empty`, `:first-child`, `:last-child`, `:only-child`, `:nth-child(An+B)`, `:disabled`, `:enabled`. Filtered `:nth-child(An+B of S)` and `:nth-last-child(An+B of S)` accept selector lists and re-evaluate sibling membership in runtime XML. Also supports `:nth-last-child`, `:nth-of-type`, `:nth-last-of-type`, first/last/only-of-type. Matching uses parsed XML, excluding generated children. |
| Interactive states | Runtime XML matches `:hover`, `:focus`, `:focus-visible`, `:focus-within`, `:checked` and `:active`, including ancestors, siblings and logical selectors. A single target state for transform, background color, opacity or offset distance uses the existing motion sampler on interactive controls. Keyboard focus is visible. Pointer focus is not. |
| Cascade | Specificity, source order and `!important` within the supported rules. Inherited text styles and custom properties. Nested and anonymous `@layer` blocks, dotted names and order lists (up to 64 levels), reversed importance order, and `revert-layer` by exact property, including reset of physical longhands by margin, padding, inset and all. `inherit`, `initial`, `unset` and `revert` use the [listed defaults](crates/ui/canto-ui/src/style/wide.rs). The base-rule reset `all` accepts initial, unset and revert. It keeps custom properties and writing direction. Margin, padding and inset inherit their four physical sides, including longhand overrides. Logical shorthand inheritance remains limited. |
| Generated content | Runtime XML accepts unconditional `::before` and `::after` text boxes with `content` strings and `attr(name)`. Generated text is evaluated at mount, separately tested outside the declaration catalog. A host’s own nonempty text becomes a synthetic child. |
| Variables and math | `--name`, `var(--name, fallback)`, `calc()`, `min()`, `max()`, `clamp()`, `abs()`, `sign()`, `hypot()`, `mod()` and `rem()`. Unitless inputs also support `sqrt()`, `pow()`, `exp()` and `log()`. Length math resolves percentages against a property-dependent reference. Top-level untyped `@function` definitions accept custom-property arguments and a single `result:` expression. Keep whitespace around binary `+` and `-`. |
| Lengths and colors | `px`, `%`, `em`, `rem`, `vw`, `vh`, `vmin`, `vmax` where the property accepts the resolved unit. Layout also accepts unitless pixel lengths. Colors use the Rust `color` parser including hex, named, RGB, HSL and OKLCH, converted to 8-bit sRGB for painting. Two-stop `color-mix` supports sRGB, linear sRGB, Lab, Lch, Oklab, Oklch, HSL, HWB and Display P3, including percentages and polar hue routes. |

Use [the design system](docs/styles.md#design-tokens-and-the-aster-dashboard) to apply bundled glass, dark, light or minimal presets, override tokens and reuse button and form styles.

See the [Kinetic Bloom tutorial](docs/styles.md) for local and bundled `@import` and `@font-face` support via `Stylesheet`.

Canto uses `cssparser` for tokenization. Invalid syntax and unsupported matched declarations can return errors from `Ui::parse` or `Ui::try_layout`. Validate responsive styles at each target size. Unmatched declarations may only be checked when their rules become active.

### Runtime changes and diagnostics

Use `Ui::set_class(id, classes)` to replace a runtime XML class list. Use `toggle_class(id, token, enabled)` to change one class, `set_property(id, name, value)` for one inline property, `set_inline_style(id, declarations)` to replace inline declarations, `set_variable(id, name, value)` and `remove_variable(id, name)` for individual custom properties, and `set_checked(id, checked)` to update checked state. XML `style` attributes also participate in the cascade. Inline declarations take priority within their importance level. Call `try_layout` to validate and apply changes before reading bounds or computed styles.

Generated content is fixed at mount. Compiled views retain precomputed rule indices and support inline overrides, but lack XML metadata for runtime selector rematching. `Ui::attribute` reads the source attributes and current class. Programmatic inline overrides do not rewrite the source style attribute.

`Ui::parse` remains strict. `Ui::parse_tolerant` skips unsupported declarations reported by the style setter on matched rules. Read `ui.css_warnings()` after layout for deduplicated warnings, including responsive matches. Lines and columns start at one in the stylesheet or individual inline style. Tokenization, invalid selectors, unresolved variables and other value errors can still fail parsing or layout.

## 2. Layout

At a fixed viewport, local class and inline changes resolve the span containing affected subtrees. Simple sibling rules rescan the affected suffix of the parent. A single compound with a simple descendant or child `:has()` also rematches ancestors. Simple state changes recheck the previous and next target paths. Complex relationships can still trigger a full selector scan. Layout reuses the existing Taffy tree and skips measurement for paint-only changes on empty boxes. Text-bearing nodes use conservative remeasurement. Order changes, parent-dependent expressions and container queries can require broader work. `Ui::layout_stats()` reports style resolutions, layout passes and leaf callbacks from the last uncached layout.

[Layout values](crates/ui/canto-ui/src/layout.rs) · [Measurement and hit testing](crates/ui/canto-ui/src/ui.rs)

- Containers default to flex columns with `flex-shrink: 0`. Supported `display` modes include flex, grid, block, table, table-row, table-cell and none. `box-sizing` and `direction` pass through to Taffy.
- Use `width`, `height`, their min/max forms and `aspect-ratio`. Logical inline and block sizes have min/max forms for horizontal writing. Dimensions accept lengths, percentages and selected intrinsic sizes such as `min-content` and `max-content`. The root fills the viewport.
- `margin`, `padding` and `inset` accept one to four values. Physical sides and horizontal-writing logical edges are supported. For margin, padding and inset use `-inline`, `-block`, and their `-start` and `-end` longhands. Inline edges follow inherited LTR or RTL direction. Use `position: relative` to contain absolutely positioned children. `z-index` orders siblings. Use `float` and `clear` in block formatting contexts. The `contain` property handles layout, paint, size, inline-size, content and strict. Taffy isolates layout and paint contexts. Paint containment clips visible overflow. Size containment substitutes a fixed length for each contained auto dimension, defaulting to zero. Set `contain-intrinsic-size` to one or two lengths, or use the width, height, inline-size and block-size longhands. Explicit dimensions win. This approximation does not model automatic stretch on a contained axis or remembered intrinsic sizes. Style containment has no counter or quote state to isolate. Full browser stacking contexts are outside this subset.
- Flex properties include `flex`, `flex-flow`, `flex-direction`, `flex-wrap`, `flex-grow`, `flex-shrink` and `flex-basis`. Both flex and grid accept `gap`, `row-gap`, `column-gap` and `align-*`, `justify-*`, `place-*` for items, content and self where applicable.
- For multi-column flow use `display:block; columns:12em 3`. This sets the preferred `column-width` and maximum `column-count`, in either order. Each also accepts `auto`. The normal column gap is one em. `column-fill:balance` balances whole child boxes. `auto` fills sequentially to an explicit height. A direct child with `column-span:all` starts a full-width row. Set `break-before` or `break-after` to `column`, `avoid`, `avoid-column` or `auto`. Column placement is capped at 1,000. This does not split paragraphs or other individual boxes across columns, collapse child margins or draw column rules.
- Use `display:table` with direct `display:table-row` children and `display:table-cell` grandchildren. `table-layout:auto` shares each column’s widest measured cell across rows. `fixed` uses widths from the first row. Unspecified columns share the extra space. `border-spacing` takes one length or horizontal and vertical lengths, including space around the outside cells. Use display:table-caption for an in-flow caption. XML colspan (1–1000) and rowspan (bounded by remaining rows) reserve occupied tracks. Spanning heights use the first measurement. border-collapse:collapse removes spacing while borders still paint independently. No row groups, border conflict resolution or browser min/max-content negotiation for narrow tables.
- The legacy aliases `grid-gap`, `grid-row-gap` and `grid-column-gap` map to the corresponding gap values. Grid and grid-template shorthands accept rows / columns. Grid supports `grid-template-columns`, `grid-template-rows`, quoted `grid-template-areas`, auto tracks, `grid-auto-flow`, `grid-column`, `grid-row`, their start/end longhands and `grid-area`. One track-list example is `repeat(3, minmax(0, 1fr))`.
- A grid item with `display:grid` can use `subgrid` on either template axis, or `grid-template:subgrid / subgrid`. After parent placement, it reuses the spanned track sizes, named lines and normal gaps. Explicit local gaps split the difference across the adjacent tracks. Nested grids resolve outside-in. Explicitly sized single-track children can enlarge intrinsic parent tracks on non-repeated templates. Automatic text contributions and spanning items still use the initial placement pass. Off-span placements can create implicit tracks. Adding line names after `subgrid` is unsupported. See [layout cases](tests/css_layout.rs).
- `overflow`, `overflow-x` and `overflow-y` accept visible, clip, hidden, scroll and auto. Taffy uses scroll sizing for auto. Use `Ui::scroll` to route deltas to a container and bubble past its limits. Sticky insets track the scrollport through visible wrappers and clamp at the enclosing block. Fixed descendants compensate ancestor scroll offsets through untransformed wrappers. Clipping and stacking remain local. There are no native scrollbars. An explicit `scrollbar-width` reserves 6 px for thin, 12 px for auto and zero for none in scroll layout. The default gutter stays at zero. Logical overflow-inline and overflow-block use horizontal writing. `scroll-behavior` supports smooth and auto. `scroll-snap-type`, `scroll-snap-align` and `scroll-snap-stop` use direct children. Scroll margin and padding support shorthand, physical and logical pixel offsets. Proximity uses a 15% threshold.

- `order` sorts layout inputs before sibling stacking. `visibility: hidden` hides a subtree while preserving space. `pointer-events: none` excludes a target from pointer hits. `cursor` accepts winit cursor keywords through `Ui::cursor_at`. `accent-color` sets retained slider fill.
- `overscroll-behavior`, its X and Y longhands and the inline and block aliases accept auto, contain and none. Both contain and none stop propagation at the corresponding scroll limit. Canto has no default platform overscroll animation.

## 3. Paint and assets

[Color studies](examples/visual/gallery.css) uses [the visual renderer](crates/ui/canto-ui/src/visual.rs) to draw all three posters.

![Three CSS compositions showing glass, masked gradients and blended layers](docs/color-studies.png)

| Feature | Supported syntax and limits |
| --- | --- |
| Fills | `background-color`, solid `background` and comma-separated `background` or `background-image` layers. The first layer paints on top. |
| Gradients | Linear, radial, conic and repeating variants. Linear accepts directions and angles. Radial supports circle or ellipse with closest-side, farthest-side, closest-corner or farthest-corner, one pixel radius or two axis lengths/percentages. Zero radii use the last stop. Conic accepts `from` angles. Use `at` for centers, percentages or lengths for stops, angles for conic stops. Very dense repeats have a bounded stop budget. |
| Images | Register PNG, SVG, JPEG, GIF or WebP bytes with `Canvas::load_image("mark", bytes)`, then use `url("mark")` or `<Image src="mark"/>`. No implicit filesystem or network loading. `object-fit` supports fill, contain, cover, none and scale-down. `background-size` includes contain, cover, auto and 100% 100%. `object-position` and `background-position` support one or two keywords, lengths or percentages. Use `background-position-x/y`, `background-size` with a length pair, and `background-repeat` (repeat, no-repeat, repeat-x, repeat-y) for image tiles. Tile sets exceeding 16,384 copies are skipped. `background-origin` and `background-clip` accept padding-box or border-box. |
| Borders | `border`, individual sides, width/style/color shorthands and side longhands. Solid, dashed, dotted, double, inset, outset, groove, ridge, none and hidden. Relief shading uses fixed light and dark tints. A standalone border color keeps the original paint-only 1 px edge. `border-radius` accepts one to four circular radii or individual corners. Percentages use the shorter dimension. Logical inline/block border widths, colors, styles, sides and corner radii respect inherited direction. `outline` accepts color, width, style and offset longhands. |
| Image borders | `border-image` supports a registered URL, slice values, optional fill, slash-separated widths and outsets, then repeat modes. The corresponding source, slice, width, outset and repeat longhands work independently. Use stretch, repeat, round or space per axis. Missing assets fall back to the ordinary border. |
| Shadows | Multiple `box-shadow` layers with optional spread and inset. Their softness is approximated with box gradients. `text-shadow` accepts offsets, blur and color. |

The [nine-slice renderer](crates/ui/canto-ui/src/visual/slice.rs) maps source pixels or percentages to destination widths in CSS pixels, percentages, border-width multiples or auto. Outsets accept pixels and border-width multiples. A filled center stretches. Edge repetition starts at the first edge, with a 4,096-copy budget per strip. This subset uses rectangular corners and no implicit network or disk loads.

### Vector primitives and corner shapes

A retained `<Path/>`, `<Circle/>`, `<Ellipse/>` or `<Rect/>` can draw local geometry using CSS. Specify the layout box with width and height. A path accepts `d: path("M0 0 L12 12 L24 0 Z")`. Circle and ellipse coordinates use `cx`, `cy` and `r` or `rx` and `ry`. Rectangles use local x, y, rx and ry offsets. SVG paint properties include fill and stroke colors, their opacity values, fill-rule, stroke width, cap, join, miter limit, dash array, dash offset, paint order, shape-rendering and vector-effect. Non-scaling stroke uses the average world scale. The geometry is rendered within Canto's layout system. Hit testing still uses layout boxes.

For a Path, `marker`, `marker-start`, `marker-mid` and `marker-end` accept none or a registered image URL. The renderer centers an unrotated icon at each applicable path endpoint in source-image units. These are local assets rather than external SVG marker definitions.

The [CSS Borders Level 4 draft](https://drafts.csswg.org/css-borders-4/#corner-shaping) defines additional physical and logical corner properties. Our [corner renderer](crates/ui/canto-ui/src/visual/corners.rs) supports 17 shape declarations, 17 combined size and shape declarations and eight side radius shorthands. Use round, square, scoop, squircle, bevel, notch or `superellipse(k)`. The latter clamps numeric k to ±10. Radius pairs are circular and the non-round curves use a bounded set of segments. Outlines and shadow softness remain approximations. These draft names are tracked separately because the specification can change.

```css
.ticket {
    corner: 12px 24px squircle bevel;
    corner-block-start-shape: notch round;
}
```

## 4. Text

[Typography](crates/ui/canto-ui/src/typography.rs) shares font measurement and drawing. Use `Ui::set_text` when changed text should trigger layout.

- `font-family` accepts fallback lists. Inter and DM Serif Display are bundled. Register additional faces with `Ui::register_font`. Glyph coverage, including emoji, depends on the loaded fonts.
- `font-size`, `font` shorthand with optional italic and weight then a px size, optional /line-height and a family list, numeric or normal/bold `font-weight`, normal/italic `font-style`, `font-variation-settings`, `color`, `letter-spacing`, `line-height` and left/center/right or direction-aware start/end `text-align`. Plain text supports horizontal-tb, sideways-rl and sideways-lr `writing-mode` with rotated line layout and selection. This does not change container flow or implement upright vertical glyph shaping.
- `white-space` controls wrapping for normal, pre-wrap, pre and nowrap. `overflow-wrap` accepts normal, anywhere or break-word. `text-overflow` accepts clip or ellipsis. Truncation respects grapheme boundaries. The legacy word-wrap alias maps to overflow-wrap. Text-wrap and text-wrap-mode support wrap and nowrap.
- `text-decoration` and `text-decoration-line` accept underline, overline, line-through and none. `user-select` accepts auto, text and none. Drag selection and `Ui::selected_text` cover one element at a time.

Custom decorations support color, style, thickness, underline offset and position. The retained text engine also accepts font-width, font-stretch, optical sizing, last-line alignment, line-clamp, max-lines, word-break, text-indent, case transforms and fixed-space tabs. Variable axes require a compatible font. See [behavior and limitations](docs/widgets.md) and [layout, selection and pixel tests](tests/text_styles.rs).

## 5. GPU effects

[Compositing](crates/ui/canto-ui/src/visual/effects.rs) uses FemtoVG layers on wgpu.

| Feature | Supported syntax and limits |
| --- | --- |
| Group effects | `opacity` fades the subtree. `filter` accepts chains of blur, brightness, contrast, saturate, hue-rotate, grayscale, sepia, invert, opacity and drop-shadow functions. |
| Glass | Adjacent CSS blur functions combine by adding their variances in filter and backdrop-filter. `backdrop-filter: blur(12px)` requires readable output and no ancestor layer capture. Without a readable backdrop, the foreground still paints. |
| Clipping and masks | `clip-path` accepts inset with optional round, circle, ellipse, polygon, rect, xywh with optional round and quoted SVG path data. Clip-rule chooses winding. Polygon also accepts an explicit evenodd or nonzero prefix. The legacy clip property supports rect() or auto. `mask-image` or `mask` accepts a registered image URL. Up to eight URLs can be combined with `mask-composite: intersect`. Two layers can use `mask-composite: subtract` when the lower mask is alpha. Comma-separated mask-size, mask-position and mask-mode values cycle across layers. `mask-mode` selects alpha, match-source (alpha for images) or luminance. Mask placement assumes axis-aligned geometry. Mask size accepts contain, cover, auto, or one or two axis lengths, percentages or auto. Omitting mask-size preserves the full-box default. Mask position, mask-origin and mask-clip place the images within a padding-box or border-box. Clip shapes and masks are visual effects, not custom hit regions. |
| Blending | Use `background-blend-mode` with a list of blend modes for isolated background layers. Use `isolation: isolate` on the parent to give `mix-blend-mode` a readable backdrop. Modes include multiply, screen, overlay, darken, lighten, color-dodge, color-burn, hard-light, soft-light, difference, exclusion, hue, saturation, color, luminosity and plus-lighter. |
| WGSL | Rust can bind a [shader output](crates/ui/canto-ui/src/shader.rs) as a named image for CSS. For custom paint, use `background-image: paint(name)` after registering an image or shader viewport. The [material gallery](docs/graphics.md) demonstrates sampled passes and shader reloading. CSS does not execute shader source directly. |

`Ui::parse_with_filters(xml, css, svg)` accepts an in-memory SVG document containing named filter definitions. Reference them with `filter: url(#mist)` or combine with CSS filter functions. The [parser](crates/ui/canto-ui/src/visual/filters.rs) supports linear chains of up to 32 Gaussian blur, morphology, offset, color matrix and turbulence primitives. Set `color-interpolation-filters: sRGB` on the target for sRGB processing. The default is linear RGB. A primitive can reference an earlier result by name or restart from SourceGraphic. Two-input operations, external references and SVG filter regions are outside this subset.

## 6. Motion

[Timing](crates/ui/canto-animation/src/timing.rs) · [Transforms](crates/ui/canto-ui/src/motion/transform.rs) · [Keyframes](crates/ui/canto-ui/src/keyframes.rs)

- Animate `opacity`, solid `background` or `background-color`, `transform` and `offset-distance`. `transition` takes comma-separated property, duration, easing and optional delay entries. `all` targets these properties. Times use ms or s. Longhands include transition-property, duration, delay and timing-function. Transitions also interpolate plain text color, uniform border-color and a single box-shadow, including focus changes, interruptions and fading to or from none. Inset changes are discrete. Width and height transitions (including inline-size and block-size) independently scale the painted box and hit area after layout. Both bounds must be nonzero. Siblings use final geometry immediately. Explicit layout-transition takes precedence. These additional transitions use the UI sampler and do not extend keyframe syntax.
- `@keyframes` accepts from, to and percentage stops. A stop can set animation-timing-function for its outgoing property segments. Equal offsets merge in source order. Local easing uses UI sampling. `animation` starts one or more named tracks with positive durations. Alternatively set `animation-name` with `animation-duration`. Set duration, delay, timing-function, direction, fill-mode, iteration-count and play-state longhands after the shorthand. Iteration counts accept positive numbers, including fractions, or infinite.
- Easing includes linear, ease, ease-in, ease-out, ease-in-out, cubic-bezier, steps, step-start and step-end. Canto adds `spring(mass, stiffness, damping)` with an optional fourth argument for initial velocity in progress units per normalized duration and `layout-transition` for animated position and size changes.
- 2D transforms include translate, rotate, scale, skew and matrix, with `transform-origin`. Static individual translate, rotate and scale properties compose before the transform list. `offset-path: path("M0 0 L100 50")` accepts a single continuous SVG subpath and aligns to its tangent. Use pixels or percentages for `offset-distance`. The `offset` shorthand accepts a path followed by optional distance and rotation. Set `offset-position` to a logical-pixel x/y pair to shift the path from its local origin. Auto and normal leave that origin unchanged. `offset-rotate` accepts auto, reverse or an angle. Use `offset-anchor: center` to place the center of the moving element on the path. Other positions accept the same keywords, percentages and lengths as transform-origin. A [ProjectedScene root](examples/shader/plane.css) supports perspective(), translateZ(), rotateY() and rotateX() in that order. Render to a `ProjectedPlane`, sample `Ui::projection(scale)` and render the plane to the target. This projects one centered surface. Use `Camera::unproject` to map pointer pixels to the source plane. 3D state selectors remain unsupported on this root.
- For [nested planes](docs/graphics.md#plane-projection), give the parent `perspective` or `transform-style: preserve-3d`. Children accept translateZ, translate3d, rotateY and rotateX within the supported composition order. The parent’s `perspective-origin` controls the vanishing point. Depth sorting within a z-index requires preserve-3d. Use `backface-visibility: hidden` to cull reversed planes. Normal Ui drawing and hit testing flatten at each origin. For a host-provided texture, `Ui::plane_map(index)` composes the current nested 3D transforms, perspective origins and preserve-3d boundaries. Pass this map to `MappedPlane::render` and use `PlaneMap::unproject([x / width, y / height])` to obtain local UV for input. The pass clears a separate target to transparent. The host handles clipping and compositing multiple planes. Fixed, sticky and near-plane crossing surfaces return no map.
- Give corresponding elements a unique `view-transition-name` in each view. Set `layout-transition: 300ms ease` on the destination. After laying out both views, call `new.transition_from(&old, None)?` before drawing. Pass `Some("card")` to target elements whose `view-transition-class` contains card. This animates rectangles using the destination content. There is no screenshot crossfade.
- Set `animation-timeline: scroll()` after the animation shorthand to use ancestor scroll progress. Vertical progress takes priority when both axes scroll. Select `scroll(x)` or `scroll(y)` for independent axes, with inline and block aliases for horizontal layout. The endpoint GPU path accepts shared local easing at the initial stop. Separate property curves use UI sampling. Use `auto` for the clock. For scroll tracks, `animation-range`, `animation-range-start` and `animation-range-end` accept percentages or normal. Keyframe values can reference inherited variables, currentColor and contextual dimensions.

See [Kinetic Bloom](docs/styles.md) for gesture physics, an editable timeline, SVG path morphing, a Lottie transform subset and GPU particles.

## 7. Responsive rules and inspection

- `@media` and `@container` accept width, height, inline or block size, orientation and aspect ratio. Use min/max feature names or ranges such as `(480px <= width < 960px)`. Combine tests with and, or, not or comma-separated alternatives. Screen and all match, print does not. Query em and rem use the 14 px initial size.
- Set `container: card / inline-size` or use `container-name` and `container-type`. A query like `@container card (width >= 320px)` uses the nearest matching ancestor with the required axes. Height and aspect ratio require `size`. Container units cqw, cqh, cqi, cqb, cqmin and cqmax use the nearest eligible axis. When no containers are declared, unnamed queries and units keep the immediate parent as a fallback. A second layout pass resolves sizes. Deep chains of mutually dependent sizes may need explicit dimensions. Small, large and dynamic viewport lengths share the desktop window dimensions. Absolute lengths use 96 logical pixels per inch.
- `Ui::set_dark` sets the media preference. The color-scheme property selects a local light-dark() branch. CurrentColor resolves against the element’s text color. `@supports` accepts selector() and concrete declarations that the direct property parser understands. Properties needing external context, such as animation-name, are outside these probes.
- `Ui::inspect_at` returns the element index at a point. `Ui::computed` exposes resolved declarations, not a full browser CSSOM. `Ui::motion_info` reports opacity and translation. `Ui::draw_at` renders at supplied elapsed times for deterministic checks.

Motion Studio handles wheel events. Press **I** or **F1** for the [inspector](crates/ui/canto-ui/src/inspector.rs), **T** to change color scheme and **R** to replay keyframes. The inspector samples CPU times and does not measure GPU completion.

Use `cargo run -- --live` for file reloading. [LiveView](crates/ui/canto-ui/src/live.rs) checks the two files from the window loop, validates a replacement, then swaps trees. Studio retains the Rust model. Focus, selection and animation clocks belong to the replaced tree. An invalid save leaves the existing view on screen.

## Verification

Run `cargo test --test css_coverage -- --nocapture` for the count. Run `cargo test --all-targets` to exercise the implementation. Test names below are useful filters for narrower runs. GPU snapshots need a compatible device.

| Area | Checks |
| --- | --- |
| Rules and responsive layout | `cascade_variables_math_and_structural_selectors`, `responsive_style_and_text_measurement` |
| Flex and grid | `physical_edges_and_longhand_overrides`, `flex_wrap_uses_correct_row_and_column_gaps`, `named_areas_and_repeated_tracks`, `scroll_hit_testing_clipping_sticky_and_timeline` |
| Paint and effects | `stops_and_directions`, `widths_and_radii`, `shadow_layers_and_assets`, `chain_order_and_validation`, `shape_validation` |
| Text | `dynamic_family_fallback_and_measurement`, `wrap_preserves_graphemes_and_hard_breaks`, `selection_respects_graphemes_and_ellipsis` |
| Motion | `combine_animations_and_pause_one`, `arc_length_interpolation`, `layout_motion_interpolates_position_and_size` |
| Shapes and responsive queries | `render_vector_paths_clips_and_corners` (ignored, needs GPU), `logical_side_reverses_horizontally`, `theme_overrides_and_context_lengths`, `query_lists_supports_and_ranges` |
| Image borders and markers | `parse_image_edges_and_fit_small_destinations`, `nine_slice_frame_and_path_marker_pixels` (ignored, needs GPU) |
| GPU preview | `cargo run --example visual -- target/color-studies.png` |

### Browser reference cases

[Chromium geometry](tests/chromium_geometry.json) records the B element's
x, y, width and height at 240 × 120 CSS pixels. The ten cases align initial
display, sizing and flex defaults explicitly. Regenerate with
`python3 comparisons/css/chromium.py /path/to/chrome` and run
`cargo test --locked -p canto-canvas --test css_conformance chromium_geometry`.
The test consumes checked-in measurements and does not launch a browser.

## Modular CSS additions (267–276)

The [incremental checks](tests/css_next.rs) cover these extensions. The
[Chromium fixture](tests/chromium_geometry.json) compares 19 rectangle
measurements, regenerated with Chrome 159.0.8154.113. Run
`cargo test -p canto-canvas --test css_next --test css_conformance`.
The [style sweeps](comparisons/css-next/README.md) are separate CPU probes.

- Small, large and dynamic viewport units support logical axes and min/max.
  All variants resolve to the active native viewport in horizontal writing.
- The grid shorthand accepts implicit tracks with `auto-flow` and optional
  `dense` on one side of the slash.
- An unnamed `@container style(--density:compact)` compares serialized custom
  property tokens on the direct parent. `style(--density)` checks existence.
  Named style queries use the closest matching named ancestor. Boolean combinations and typed value equivalence remain open.
- Nested selector functions can reference `&`. Parent lists now share maximum
  specificity and repeated anchors can address distinct members. Layer rollback also clears matching
  flex, gap, placement, overflow and alignment longhands within the same layer.
- Mask and background origin and clip accept repeating border-box and
  padding-box lists. Mask clip additionally accepts no-clip. Each background
  blend uses its own geometry. The existing mask composition limits apply.
- `rotate3d` accepts nonzero axis vectors, `scale3d` requires unit z and
  `matrix3d` accepts planar affine matrices. The existing camera ordering and
  nested-plane flattening apply. These are not general 3D scene transforms.
- Scroll timelines can target `self`, `root` or `nearest` with an optional
  axis in either order. Named timelines and view progress remain outside this subset.

## CSS 3 development cycle (327–336)

[Behavior tests](tests/css3.rs) and [CPU probes](comparisons/css3/README.md)
cover these additions. The local browser fixture includes four new geometry
cases for computed custom properties, safe alignment, named style queries
and repeated nesting anchors.

- Custom property aliases resolve in the declaring element before inheritance.
  Expansion is bounded. CSS-wide registration with `@property` is not implemented.
- `place-content`, `place-items` and `place-self` accept separate safety modifiers.
  Plain-text min-content measurement distinguishes emergency `break-word`
  breaks from `anywhere`. Rich text has its own layout path.
- Image border source, repeat and slash-separated dimensions may appear in any
  group order. The SVG filter chain accepts `SourceAlpha` and identity or linear
  `feComponentTransfer` channels. Multi-input filter graphs remain unsupported.
- A non-axis-aligned `rotate3d` is decomposed into camera yaw, pitch and planar
  roll. Nested planes still flatten at the transform origin. This does not
  introduce a depth buffer or arbitrary projective `matrix3d` support.
- Set `animation-composition` after a shorthand. Its list repeats across tracks.
  `replace` is the default. `add` supports opacity and affine transform tracks
  via CPU sampling. Additive color, path and projection tracks and
  `accumulate` are unsupported.
