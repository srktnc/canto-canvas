# Rich paragraphs and CSS animation events

## Add styled content to a text leaf

```rust
use canto_canvas::ui::{Ui, text::{Paragraph, SpanStyle}};

fn main() -> Result<(), String> {
    let mut ui = Ui::parse("<Text id='intro'/>", "Text{font-size:16px}")?;
    let mut p = Paragraph::new();
    p.push_text("See ", SpanStyle::default())
        .push_text("the guide", SpanStyle {
            link: Some("guide".into()),
            weight: Some(700.),
            underline: Some(true),
            ..Default::default()
        })
        .push_image("arrow", 14., 14.)
        .push_text(" 👩🏽‍💻", SpanStyle::default());
    ui.set_paragraph("intro", p)?;
    ui.try_layout(320., 80.)?;
    assert!(ui.select_text("intro", 4, 13));
    assert_eq!(ui.selected_text(), Some("the guide"));
    Ok(())
}
```

Supply named SVG or PNG assets through `Canvas::load_image` before drawing.
An inline image occupies a U+FFFC object replacement character.
The library ships Inter and DM
Serif Display. Register fonts covering the other scripts you need through
`Ui::register_font`. Span families take priority, followed by the two
bundled families and registered fallbacks in registration order. The paint
stack holds up to eight distinct faces.

`Ui::link_at(x, y)` returns the link identifier at a viewport point. Resolve
that identifier in your pointer handler. Canto never opens a URL automatically.
Pointer selection and `select_text` operate on logical UTF-8 byte positions.
A span boundary or selection endpoint inside an extended grapheme is rejected.
Calling `set_text` returns the leaf to plain text, even with the same string.

The GPU path uses the same shaped advances and bidirectional line order for
wrapping, picking and drawing. Paragraphs up to 16 KiB retain their last
layout. Font registration, a changed width or a full style/layout pass
invalidate it. Runs are vertically centered on each line. Rich paragraphs
support inherited fonts, line height, alignment, wrapping and shadows.
Plain-text case transformations, line clamping, custom decoration patterns
and ellipsis do not apply to rich runs. The simple CPU renderer uses plain text.

## System color emoji

Plain GPU text leaves, `Paragraph::push_text` and editor lines automatically
use supported system emoji. Canto shapes each extended grapheme as a unit.
A matching color glyph occupies one em plus letter spacing. Selection and
copy preserve the original sequence, including skin tones and joiners.
U+FE0F requests emoji presentation and U+FE0E requests text presentation.

Canto looks for Apple Color Emoji on macOS, Segoe UI Emoji on Windows
and Noto Color Emoji in common Linux and Android font directories.
It supports embedded PNG strikes and solid COLR/CPAL layers. The canvas
selects a strike for the display scale. Color glyphs share 514 × 514 RGBA
pages with a transparent texel border. At frame start the cache retains
the eight most recently used pages (about 8 MiB). Larger frames can allocate
temporary overflow pages to avoid overwriting pending draws. Consecutive
color glyphs in a plain line share one triangle command per page run.
Text or a page change preserves the original drawing order. Ordinary text
continues to use FemtoVG’s glyph renderer.

Run `cargo run --release --locked --example atlas_bench` to measure warm
color runs and cold sprite atlas creation, both including a GPU wait.
Compare emoji runs only on hosts with the same supported system font.
No system fonts are redistributed. Coverage varies
with the installed font. Missing glyphs, unsupported sequences and complex
COLRv1 effects fall back to ordinary text.

For fixed artwork, use `p.push_emoji("👩🏽‍💻", "developer", 20.)?` and
register the image named `developer` on the canvas. The named image takes
precedence while the Unicode sequence remains available for copy. If the
image is missing, the system emoji and text fallbacks still apply.
The low-level `Canvas::text` and simple CPU renderer use their own font paths.

## Drive and interrupt keyframes

```rust
use canto_canvas::ui::{Ui, animation::AnimationKind};
use std::time::Duration;

fn main() -> Result<(), String> {
    let mut ui = Ui::parse("<Box/>",
        "Box{animation:fade 200ms linear 2 forwards}
         @keyframes fade{from{opacity:0}to{opacity:1}}")?;
    ui.advance_animations(Duration::from_millis(400));
    let events: Vec<_> = ui.drain_animation_events().map(|e| e.kind).collect();
    assert_eq!(events, [AnimationKind::Start, AnimationKind::Iteration, AnimationKind::End]);
    Ok(())
}
```

Drawing already advances the clock. Use `advance_animations` for headless
tests with nondecreasing time since the first frame. Drain after each frame.
Events identify the element's preorder index, CSS list slot, name and
zero-based cycle. A jump across cycles reports intermediate iterations.
The queue keeps the latest 256 events. These events cover CSS keyframes only.

Changing the animation name list interrupts active tracks on that element.
`cancel_animations` cancels the view's keyframes until `restart_animations`.
Restarting active keyframes emits cancellation before the next start.
CSS transitions retarget from their current interpolated value.

Pass the host's preference to `set_reduced_motion`. On the next frame,
transitions, reflow and smooth scrolling snap to their targets. Finite
time-driven animations use their final fill state. Infinite, paused and
scroll-driven keyframes are suppressed. Restoring motion replays keyframes
unless explicitly cancelled.

For views with at least 16 active elements, the runtime can share samples of
identical time-driven animation lists. The first frame initializes each local
clock independently. Later frames can reuse a sample when base values,
resolved keyframes, timing and local start times match. The implementation
tracks up to eight distinct groups. Scroll timelines, interactive style
patches, nonzero transitions and motion paths use independent sampling.
A phase change on any track still delivers events in element and slot order.
Each element keeps its own layout, transform origin in local coordinates and
hit region. No API changes are needed. See the [paired measurements](../comparisons/render/README.md#sharing-css-animation-samples).

## Gesture limits and local easing

Run `cargo run --example motion` to drag the flower with a pointer or a single touch. Call `DragSpring::drag` with a logical position and monotonic seconds, then `release` when the contact ends. On cancellation call `stop` to discard momentum. For each subsequent frame, `advance_bounded(dt, min, max)?` returns whether to schedule another frame. Equal endpoints anchor a spring. Wider limits permit free motion with damping until edge contact. The method resolves the first contact in the timestep. Use regular frame intervals for oscillations that may cross multiple edges.

A keyframe block may contain `animation-timing-function`. It controls interpolation from that offset to the next stop for each property defined there. For example, `@keyframes pulse { from { opacity:0; animation-timing-function:steps(2,end) } 50% { opacity:0.5 } to { opacity:1 } }` uses stepped opacity in the first half, then the animation's default easing. Use standard UI sampling for this feature.

## Repeated plain labels

Plain text retains the most recent eligible wrap and line placement. The wrap
limit is 8,192 displayed UTF-8 bytes and 128 lines. Placement includes
ellipsis and mixed emoji runs. Geometry or alignment changes refresh the
placement. Changes to font registration, metrics, style or displayed text
can invalidate the wrap. Character positions are built on first selection
or hit testing and shared with highlighting.

Case conversion and tab expansion retain a separate mapping for the latest
eligible source string, up to 512 graphemes and 8,192 bytes each for input
and output. Different source strings can map to the same visible text.
Selections still use the original byte offsets. Longer inputs continue to
work without retaining the oversized result. This trades some memory per
label for less repeated shaping. See the [text measurements](../comparisons/render/README.md#text-layout-and-selection).
