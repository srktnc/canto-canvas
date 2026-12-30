| Layer | Package | Directory | Direct workspace dependencies |
| ---: | --- | --- | --- |
| 0 | `canto-audio` | `crates/extensions/canto-audio` | — |
| 0 | `canto-compiler` | `crates/language/canto-compiler` | — |
| 0 | `canto-css` | `crates/ui/canto-css` | — |
| 0 | `canto-desktop` | `crates/platform/canto-desktop` | — |
| 0 | `canto-editor` | `crates/extensions/canto-editor` | — |
| 0 | `canto-events` | `crates/ui/canto-events` | — |
| 0 | `canto-gpu` | `crates/graphics/canto-gpu` | — |
| 0 | `canto-image` | `crates/graphics/canto-image` | — |
| 0 | `canto-input` | `crates/platform/canto-input` | — |
| 0 | `canto-layout` | `crates/ui/canto-layout` | — |
| 0 | `canto-math` | `crates/foundation/canto-math` | — |
| 0 | `canto-reactive` | `crates/foundation/canto-reactive` | — |
| 0 | `canto-render` | `crates/graphics/canto-render` | — |
| 0 | `canto-terminal` | `crates/extensions/canto-terminal` | — |
| 0 | `canto-text` | `crates/graphics/canto-text` | — |
| 0 | `canto-theme` | `crates/ui/canto-theme` | — |
| 0 | `canto-virtual-list` | `crates/foundation/canto-virtual-list` | — |
| 1 | `canto-core` | `crates/foundation/canto-core` | canto-math, canto-reactive, canto-virtual-list |
| 1 | `canto-window` | `crates/platform/canto-window` | canto-gpu |
| 2 | `canto-animation` | `crates/ui/canto-animation` | canto-core |
| 2 | `canto-paint` | `crates/graphics/canto-paint` | canto-core, canto-gpu, canto-image, canto-render, canto-text |
| 2 | `canto-runtime` | `crates/ui/canto-runtime` | canto-core |
| 2 | `canto-widgets` | `crates/ui/canto-widgets` | canto-core |
| 3 | `canto-3d` | `crates/extensions/canto-3d` | canto-paint |
| 3 | `canto-shader` | `crates/graphics/canto-shader` | canto-gpu, canto-paint |
| 4 | `canto-compositor` | `crates/graphics/canto-compositor` | canto-gpu, canto-paint, canto-shader |
| 5 | `canto-canvas` | `.` | canto-animation, canto-audio, canto-compiler, canto-compositor, canto-core, canto-css, canto-desktop, canto-editor, canto-events, canto-gpu, canto-input, canto-layout, canto-paint, canto-render, canto-runtime, canto-shader, canto-terminal, canto-text, canto-theme, canto-widgets, canto-window |
| 6 | `canto-cli` | `tools/canto-cli` | canto-canvas |
| 6 | `canto-mcp` | `tools/canto-mcp` | canto-canvas |
| 6 | `canto-studio` | `apps/canto-studio` | canto-canvas |
