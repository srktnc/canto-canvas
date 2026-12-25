# Changelog

## 1.0.0-rc.1

First public preview of Canto Canvas. Evaluate the API in a small project before adopting it in a shipping application.

- Native rendering with wgpu, FemtoVG, instanced rounded boxes and cached group translations.
- Typed Rust components, reactive signals, hot reload and a CSS subset with [250 tested property names](CSS_SUPPORT.md).
- Canto Studio, an editable animation timeline and export to reusable UI and CSS files.
- Widget Gallery, virtual lists, a text editor, custom WGSL effects and the floating transparency demo.
- A Cargo CLI, an LSP server and local VS Code integration.

[Run the demos](README.md) · [Read the guide](https://srktnc.github.io/canto-canvas/) · [Review known limits](docs/release.md)

This GitHub release contains source. No crates.io package or notarized binary is implied. The supported CSS syntax, platform behavior and APIs can change before 1.0 stable.
