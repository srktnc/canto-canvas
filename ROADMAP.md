# Release status

The [developer guide](https://srktnc.github.io/canto-canvas/) and [release checks](docs/release.md) describe the current preview. The first public tag, [v1.0.0-rc.1](https://github.com/srktnc/canto-canvas/releases/tag/v1.0.0-rc.1), preserves phases 1–20. The second candidate covers the eight work areas below.

| Phase | Available to try | Limits and next checks |
| --- | --- | --- |
| 21. Native windows | [Canto Launch and Float](docs/desktop.md), native materials, global shortcut, draggable header and transparent hit regions | Test mixed-DPI placement, compositor restrictions and assistive tools on real Windows and Linux desktops |
| 22. Rendering | [Parallel preview layouts, cached surfaces](src/ui/cache.rs), [GPU tracks](src/shader/tracks.rs), [sprite atlas](src/paint/atlas.rs) and a bounded texture pool | Layout of a single tree is serial. The font atlas belongs to FemtoVG. GPU tracks cover eased rectangles, not every CSS animation. Some performance targets are open |
| 23. CSS | [Coverage matrix](CSS_SUPPORT.md), responsive ranges, SVG paths and markers, named keyframes, corners, image borders and CSS math | Browser parity, general nested 3D transforms and full SVG filters remain open. Track draft properties separately |
| 24. Components | [Design system](src/design.rs) with four palettes, shared tokens, validation, vector icons, mesh gradients and the Aster dashboard | Expand the component set and accessibility coverage |
| 25. Text | [Canto Code](docs/widgets.md), multiple cursors, search, selection, tree-sitter analysis, folds, completion and Markdown highlighting | Large files skip full analysis. Completion is lexical. Rich document layout, color emoji and broad IME coverage need further work |
| 26. Studio | [Studio 2.0](docs/studio.md), zoom, pan, selection, alignment, stacks, retiming, source preview and import | Flat scenes and bounded curves. Persistent nested groups, arbitrary CSS import and a general Bézier editor remain open |
| 27. Applications | [Gallery](https://srktnc.github.io/canto-canvas/#examples), launcher, local player, code workspace, file browser, dashboard and Forge viewport | These are interactive samples. Forge edits the scene in memory. Real audio playback requires user-supplied files |
| 28. Verification | [CI](https://github.com/srktnc/canto-canvas/actions), [reproduction steps](comparisons/README.md), local source package and GPU regressions | A stable tag requires API sign-off, longer soak and memory checks and real hardware validation across platforms |

Source is released under MIT OR Apache-2.0. The maintainer handles any crates.io upload separately.
