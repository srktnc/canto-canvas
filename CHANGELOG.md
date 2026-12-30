# Changelog

## 1.0.0-rc.3

- Add a native application builder, routed events, accessibility metadata and reactive component scopes.
- Add runtime CSS edits, optional declaration diagnostics, incremental layout counters and conformance tests.
- Support mixed inline content, link hit testing, reduced motion and keyframe lifecycle events.
- Record drawing lists and compose retained GPU layers. Bound image decoding and instance buffer caches.

- Split out canto-core, add a bounded render worker and support embedding over existing GPU scenes.
- Add SDL3, GLFW and Bevy host examples, a glTF viewport, local video decoding and CPU previews.
- Add dockable workspace tabs, linked Studio styles, a material graph and multi-document windows.
- Improve IME text editing, CSS math and layers, fractional animation and inspector counters.
- Add language bridge examples, mobile preview packaging and larger regression workloads.

- Cache retained render bundles and add named containers, local SVG effects and reloadable shader materials.
- Add a journal example, named slots, two-way bindings, grid and tree models, graphs and plots.
- Extend Studio with nested groups, snapping, layout tools, paint controls and typed bindings.
- Add Orbit platform examples, optional desktop terminal and gamepad support, local editor packages and stdio layout inspection.

## 1.0.0-rc.2

- Added native window backdrops and a keyboard launcher with optional global activation.
- Added Wave Deck, Aster, Canto Code and Forge. Local audio support requires the audio feature.
- Added Studio source editing, flat document import, zoom, pan, multi-selection, layout tools and timeline retiming.
- Added a token-based design system, vector paths, responsive query ranges and expanded CSS value support.
- Added a bounded offscreen surface pool, dirty region tracking, sprite atlases and a shader-driven track benchmark.

See [release status](ROADMAP.md) for the supported subset and open validation items.

## 1.0.0-rc.1

First public preview of Canto Canvas. Evaluate the API in a small project before adopting it in a shipping application.

- Native rendering with wgpu, FemtoVG, instanced rounded boxes and cached group translations.
- Typed Rust components, reactive signals, hot reload and a CSS subset with [250 tested property names](CSS_SUPPORT.md).
- Canto Studio, an editable animation timeline and export to reusable UI and CSS files.
- Widget Gallery, virtual lists, a text editor, custom WGSL effects and the floating transparency demo.
- A Cargo CLI, an LSP server and local VS Code integration.

[Run the demos](README.md) · [Read the guide](https://srktnc.github.io/canto-canvas/) · [Review known limits](docs/release.md)

This GitHub release contains source. No crates.io package or notarized binary is implied. The supported CSS syntax, platform behavior and APIs can change before 1.0 stable.
