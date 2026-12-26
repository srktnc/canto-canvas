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
        .push_emoji("👩🏽‍💻", "developer", 20.)?;
    ui.set_paragraph("intro", p)?;
    ui.try_layout(320., 80.)?;
    assert!(ui.select_text("intro", 4, 13));
    assert_eq!(ui.selected_text(), Some("the guide"));
    Ok(())
}
```

Supply named SVG or PNG assets through `Canvas::load_image` before drawing.
An inline image occupies a U+FFFC object replacement character. The emoji
variant preserves a single Unicode grapheme for selection and falls back
to the font stack when the image is absent. The library ships Inter and DM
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
