# Canto Canvas CSS support

Baseline at `01077df`. A supported property name can still have a limited value grammar. The list tracks behavior in Canto, not browser conformance.

| Phase | Starting point | Next milestone |
| --- | --- | --- |
| 1. Syntax | Simple tag, class and ID rules, three states, hex colors | Tokenization, cascade, custom properties, math and colors |
| 2. Layout | Column-first flex, gap, width, height and padding | Grid, sizing, positioning and scrolling |
| 3. Paint | Flat backgrounds, one-pixel borders and uniform radii | Gradients, shadows, images and borders |
| 4. Text | Explicit boxes with two embedded fonts | Measurement, wrapping, fallback and selection |
| 5. Effects | Group opacity | Filters, compositing and masks |
| 6. Motion | Centered 2D transforms, transitions and a single animation | Timing functions, multiple tracks and advanced motion |
| 7. Tools | Fixed-time PNG captures | Responsive queries, reload and inspection |

The initial test suite runs with `cargo test --all-targets`. GPU snapshots require a compatible adapter.
