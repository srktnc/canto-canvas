# Cargo workspace

Applications can depend on just `canto-canvas`. The facade re-exports the native engine in `canto-ui` and adds the recipe catalog. The existing prelude is available with the default features. The `desktop`, `audio`, `terminal`, `gamepad`, `code` and `profiling` features remain opt-in. Use a smaller package directly to avoid linking the native stack, for example `canto-compiler` for markup expansion or `canto-core` for state and geometry.

| Area | Responsibility |
| --- | --- |
| foundation | Geometry, reactive state and virtual lists |
| graphics | Device creation, draw batches, typography, images, paint and shaders |
| ui | CSS matching, layout algorithms, animation, event routing, state, widget models and themes |
| components | Form validation, immediate controls, grids, trees, docking, graphs and color and curve editors |
| design | Semantic palette tokens, vector icons and optional shadcn/ui styles |
| platform | Input, desktop services and window lifecycle |
| language | UI compilation and vocabulary |
| extensions | Document editing, audio, terminal and 3D |
| apps and tools | Studio, CLI and MCP |

Run `cargo test -p canto-css` for one package or `cargo test --workspace --all-features --all-targets` for the repository. Use `cargo run -p canto-studio --features desktop` for Studio and `cargo install --path tools/canto-cli --locked` for the CLI. Installing the facade alone no longer installs the separate tools. Studio, CLI, MCP and the 3D integration are private workspace members. The GLFW host and other framework comparisons retain their own lockfiles.

## Choosing modules

The default facade features are `ui`, `editor`, `widgets` and `shadcn`. For a local sibling checkout a native UI using only the stylesheet pack and the docking model can use this dependency.

```toml
[dependencies]
canto-canvas = { path = "../CantoCanvas", default-features = false, features = ["ui", "shadcn", "docking"] }
```

| Feature selection without defaults | Imports and costs |
| --- | --- |
| None | Rect, reactive and virtual_list. No winit or wgpu |
| render | canto_canvas::render for wgpu box batches without a window |
| docking | canto_canvas::docking for workspace state, splits and transfers without a GPU |
| ui | Native tree, CSS, drawing, window integration and compilation |
| editor | Adds editor view and text document |
| widgets | Adds Panel and Widgets, including editable controls |
| shadcn | Enables UI and canto_canvas::shadcn::stylesheet. Apply the dark class on the root for dark tokens |
| code | Adds the editor with Rust and Markdown analysis |

The [shadcn styles](../crates/design/canto-shadcn/src/components.css) are adapted from shadcn/ui under its [MIT license](../crates/design/canto-shadcn/src/licenses/shadcn-MIT.txt). Include the notice when distributing the styles. The [RJX preview](../crates/language/canto-rjx/README.md) supports typed state, record lists, enum props, computed values, scoped CSS, slots and explicit component libraries.

Use `python3 tools/check-modules.py` for isolated normal dependency checks. Run it separately from workspace tests, which combine optional features. The default examples and tests expect the full default facade. The split keeps wgpu as the graphics backend. See [measurements](../comparisons/modular/README.md).

## Dependency graph

Regenerate the table with `python3 tools/workspace.py`. Optional and platform-specific edges count. Test-only dependencies are excluded. Each layer depends only on lower layers.

| Layer | Package | Directory | Direct workspace dependencies |
| ---: | --- | --- | --- |
| 0 | `canto-audio` | `crates/extensions/canto-audio` | — |
| 0 | `canto-commands` | `crates/foundation/canto-commands` | — |
| 0 | `canto-css` | `crates/ui/canto-css` | — |
| 0 | `canto-desktop` | `crates/platform/canto-desktop` | — |
| 0 | `canto-editor` | `crates/extensions/canto-editor` | — |
| 0 | `canto-events` | `crates/ui/canto-events` | — |
| 0 | `canto-forms` | `crates/components/canto-forms` | — |
| 0 | `canto-history` | `crates/foundation/canto-history` | — |
| 0 | `canto-ime` | `crates/platform/canto-ime` | — |
| 0 | `canto-input` | `crates/platform/canto-input` | — |
| 0 | `canto-layout` | `crates/ui/canto-layout` | — |
| 0 | `canto-lsp` | `crates/language/canto-lsp` | — |
| 0 | `canto-math` | `crates/foundation/canto-math` | — |
| 0 | `canto-parser` | `crates/language/canto-parser` | — |
| 0 | `canto-reactive` | `crates/foundation/canto-reactive` | — |
| 0 | `canto-render` | `crates/graphics/canto-render` | — |
| 0 | `canto-rhi` | `crates/graphics/canto-rhi` | — |
| 0 | `canto-shadcn` | `crates/design/canto-shadcn` | — |
| 0 | `canto-terminal` | `crates/extensions/canto-terminal` | — |
| 0 | `canto-tokens` | `crates/design/canto-tokens` | — |
| 0 | `canto-vector` | `crates/graphics/canto-vector` | — |
| 0 | `canto-virtual-list` | `crates/foundation/canto-virtual-list` | — |
| 1 | `canto-accessibility` | `crates/ui/canto-accessibility` | canto-math |
| 1 | `canto-behavior` | `crates/ui/canto-behavior` | canto-math |
| 1 | `canto-clipboard` | `crates/platform/canto-clipboard` | canto-editor |
| 1 | `canto-codegen` | `crates/language/canto-codegen` | canto-parser |
| 1 | `canto-core` | `crates/foundation/canto-core` | canto-math, canto-reactive, canto-virtual-list |
| 1 | `canto-gpu` | `crates/graphics/canto-gpu` | canto-rhi |
| 1 | `canto-image` | `crates/graphics/canto-image` | canto-vector |
| 1 | `canto-style` | `crates/ui/canto-style` | canto-css |
| 1 | `canto-syntax` | `crates/extensions/canto-syntax` | canto-editor |
| 1 | `canto-text` | `crates/graphics/canto-text` | canto-vector |
| 1 | `canto-theme` | `crates/ui/canto-theme` | canto-tokens |
| 1 | `canto-tree` | `crates/ui/canto-tree` | canto-math |
| 2 | `canto-animation` | `crates/ui/canto-animation` | canto-core |
| 2 | `canto-atlas` | `crates/graphics/canto-atlas` | canto-image, canto-math |
| 2 | `canto-compiler` | `crates/language/canto-compiler` | canto-codegen, canto-parser |
| 2 | `canto-data-grid` | `crates/components/canto-data-grid` | canto-core |
| 2 | `canto-docking` | `crates/components/canto-docking` | canto-core |
| 2 | `canto-runtime` | `crates/ui/canto-runtime` | canto-core, canto-forms, canto-history |
| 2 | `canto-tree-view` | `crates/components/canto-tree-view` | canto-core |
| 2 | `canto-window` | `crates/platform/canto-window` | canto-gpu |
| 3 | `canto-paint` | `crates/graphics/canto-paint` | canto-atlas, canto-core, canto-gpu, canto-image, canto-render, canto-rhi, canto-text |
| 3 | `canto-rjx` | `crates/language/canto-rjx` | canto-compiler, canto-parser |
| 3 | `canto-widgets` | `crates/ui/canto-widgets` | canto-data-grid, canto-docking |
| 4 | `canto-3d` | `crates/extensions/canto-3d` | canto-paint |
| 4 | `canto-editor-view` | `crates/extensions/canto-editor-view` | canto-clipboard, canto-editor, canto-ime, canto-paint, canto-syntax, canto-text |
| 4 | `canto-icons` | `crates/design/canto-icons` | canto-paint |
| 4 | `canto-node-graph` | `crates/components/canto-node-graph` | canto-events, canto-paint |
| 4 | `canto-primitives` | `crates/components/canto-primitives` | canto-paint |
| 4 | `canto-shader` | `crates/graphics/canto-shader` | canto-gpu, canto-paint |
| 5 | `canto-color-picker` | `crates/components/canto-color-picker` | canto-paint, canto-primitives |
| 5 | `canto-compositor` | `crates/graphics/canto-compositor` | canto-gpu, canto-paint, canto-shader |
| 5 | `canto-curve-editor` | `crates/components/canto-curve-editor` | canto-animation, canto-paint, canto-primitives |
| 6 | `canto-controls` | `crates/components/canto-controls` | canto-behavior, canto-color-picker, canto-commands, canto-curve-editor, canto-data-grid, canto-editor-view, canto-events, canto-history, canto-node-graph, canto-paint, canto-primitives, canto-terminal, canto-tree-view, canto-widgets |
| 7 | `canto-ui` | `crates/ui/canto-ui` | canto-accessibility, canto-animation, canto-audio, canto-compiler, canto-compositor, canto-controls, canto-core, canto-css, canto-desktop, canto-editor, canto-editor-view, canto-events, canto-gpu, canto-icons, canto-input, canto-layout, canto-paint, canto-render, canto-rjx, canto-runtime, canto-shadcn, canto-shader, canto-style, canto-syntax, canto-terminal, canto-text, canto-theme, canto-tree, canto-window |
| 8 | `canto-canvas` | `.` | canto-core, canto-docking, canto-render, canto-ui |
| 9 | `canto-cli` | `tools/canto-cli` | canto-canvas, canto-lsp |
| 9 | `canto-mcp` | `tools/canto-mcp` | canto-canvas |
| 9 | `canto-studio` | `apps/canto-studio` | canto-canvas |
