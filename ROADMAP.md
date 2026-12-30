# Release status

The [developer guide](https://srktnc.github.io/canto-canvas/) and [release checks](docs/release.md) describe the current preview. The first public tag, [v1.0.0-rc.1](https://github.com/srktnc/canto-canvas/releases/tag/v1.0.0-rc.1), preserves phases 1–20. The second candidate covers the eight work areas below.

| Phase | Available to try | Limits and next checks |
| --- | --- | --- |
| 21. Native windows | [Canto Launch and Float](docs/desktop.md), native materials, global shortcut, draggable header and transparent hit regions | Test mixed-DPI placement, compositor restrictions and assistive tools on real Windows and Linux desktops |
| 22. Rendering | [Parallel preview layouts, cached surfaces](crates/ui/canto-ui/src/ui/cache.rs), [GPU tracks](crates/graphics/canto-shader/src/tracks.rs), [sprite atlas](crates/graphics/canto-paint/src/atlas.rs) and a bounded texture pool | Layout of a single tree is serial. The font atlas belongs to FemtoVG. GPU tracks cover eased rectangles, not every CSS animation. Some performance targets are open |
| 23. CSS | [Coverage matrix](CSS_SUPPORT.md), responsive ranges, SVG paths and markers, named keyframes, corners, image borders and CSS math | Browser parity, general nested 3D transforms and full SVG filters remain open. Track draft properties separately |
| 24. Components | [Design system](crates/ui/canto-ui/src/design.rs) with four palettes, shared tokens, validation, vector icons, mesh gradients and the Aster dashboard | Expand the component set and accessibility coverage |
| 25. Text | [Canto Code](docs/widgets.md), multiple cursors, search, selection, tree-sitter analysis, folds, completion and Markdown highlighting | Large files skip full analysis. Completion is lexical. Rich document layout, color emoji and broad IME coverage need further work |
| 26. Studio | [Studio 2.0](docs/studio.md), zoom, pan, selection, alignment, stacks, retiming, source preview and import | Flat scenes and bounded curves. Persistent nested groups, arbitrary CSS import and a general Bézier editor remain open |
| 27. Applications | [Gallery](https://srktnc.github.io/canto-canvas/#examples), launcher, local player, code workspace, file browser, dashboard and Forge viewport | These are interactive samples. Forge edits the scene in memory. Real audio playback requires user-supplied files |
| 28. Verification | [CI](https://github.com/srktnc/canto-canvas/actions), [reproduction steps](comparisons/README.md), local source package and GPU regressions | A stable tag requires API sign-off, longer soak and memory checks and real hardware validation across platforms |

Source is released under MIT OR Apache-2.0. The maintainer handles any crates.io upload separately.

## Development branch

These changes follow RC2. The final column tracks what still needs implementation or verification before a stable release.

| Phase | Available to try | Open work |
| --- | --- | --- |
| 29. Rendering | [Retained GPU bundles](crates/graphics/canto-paint/src/boxes.rs) and buffer invalidation | Frame budgets, input latency and memory measurements across adapters |
| 30. Applications | [Journal](docs/application.md), routes, typed settings, scopes, asynchronous resources and undo | Broader application lifecycle and recovery testing |
| 31. Components | [Named slots and bindings](docs/components.md), static component reload | Rebuilds for generated Rust types |
| 32. CSS | [343 CSS names, 42 draft names and one extension](CSS_SUPPORT.md), containment, local filters and plane projection | 400-name goal, general perspective and browser compatibility |
| 33. Materials | [Live WGSL, refraction, particles and sampled textures](docs/graphics.md) | Applications still supply decoded video and 3D content |
| 34. Controls | [Editable data, trees, graphs, plots and terminal sessions](docs/data-widgets.md) | Full terminal UI, advanced docking and rich document editing |
| 35. Studio | [Groups, layout, paths, gradients, easing and bindings](docs/studio.md) | Linked instances, shader graphs and general XML round trips |
| 36. Platforms | [WebGPU, iOS simulator build, Android activity and touch](docs/portable.md) | Mobile packages and hardware input validation |
| 37. Tools | [Editor packages](editors/vscode/README.md), templates and [stdio inspection](docs/portable.md#local-tools) | Marketplace publication and full JetBrains integration |
| 38. Stable release | [Build and package checks](docs/release.md) | API review, long-running tests, signed distribution and device qualification |

### Render timing sample

One local run per build on an Apple M4 Max using Metal, 1280 × 800, 20 warmups and 120 forced frames per case. Values are median wall time in milliseconds for 1,000 tiles, including the GPU wait and excluding presentation. See the [benchmark setup](comparisons/README.md) for the workload. The two runs do not isolate individual code changes.

| Motion | Before | Development | Target |
| --- | ---: | ---: | ---: |
| Static | 0.233 | 0.222 | 0.100 |
| Group | 0.296 | 0.273 | 0.150 |
| Independent | 0.514 | 0.432 | 0.250 |

## Engine integration in progress

| Phase | Implemented | Remaining scope |
| --- | --- | --- |
| 39. Modules | [canto-core](crates/foundation/canto-core/src/lib.rs) isolates geometry, signals, memoization and virtual scrolling. The canvas re-exports existing paths. | Separate further subsystems where independent consumers justify it. |
| 40. Host integration | [A host-owned wgpu device and overlay](docs/embedding.md) with physical input conversion and deterministic frame time | See the newer host examples below. Native Vulkan handles require a separate interop design. |
| 41. Rendering | Paint-only animations skip subtree matrix updates. A pixel test checks preservation of the underlying scene on both drawing paths. | Render threading, broader damage tracking and measured frame budgets. |
| 42. Reactivity | `Computed::with` borrows cached results, including non-Clone values. Repeated identical text preserves cached layout. | Incremental layout for changed content and frame scheduling across views. |

## Work since the first integration preview

Each row records a working deliverable and its remaining limitations. These are development milestones. A stable release still requires the checks below.

| Phase | Available | Remaining |
| --- | --- | --- |
| 39–42. Host and rendering | [SDL3, GLFW and Bevy](integrations/README.md), bounded worker and selective text relayout | Native Vulkan interoperability, broad incremental layout and GPU budgets |
| 43. Text | Grapheme-aware editing, Unicode word motion, IME selection ranges and fallback editor fonts | Color emoji, document-wide rich text and native IME matrix |
| 44. CSS | [Nested cascade layers and nine math functions](CSS_SUPPORT.md) | 343 standard names, 42 draft names and an extension. The 500-name stretch target and broader conformance remain open |
| 45. Animation | [Springs, inertia, repeat and blend](crates/ui/canto-ui/src/choreography.rs), fractional animation iterations | Hardware frame pacing checks at 120–240 Hz |
| 46–47. Widgets and workspace | [Tab stacks, splits, floating panels and persistent Forge layouts](docs/widgets.md) | Cross-window tab transfer, extended controls and full keyboard accessibility |
| 48. Media | [glTF and GLB meshes, metallic-roughness shading, normal maps, mipmaps, alpha modes, per-node pose editing, GPU skinning, morph targets, clip crossfades, APNG export, orbit and picking](integrations/README.md), FFmpeg frames and GPU upload | Shared Bevy render textures, editable track export and synchronized media playback |
| 49. Desktop | Window placement restoration, lifecycle hooks and native services | Mixed-DPI hardware, compositor and assistive technology checks |
| 50. DevTools | [Frame counters, styles, event categories and JSON trace](docs/engine.md) | GPU captures, heap profiling and dependency graph |
| 51. Studio | [Linked appearances, independent windows, material graph and WGSL export](docs/studio.md) | Independent scenes per board, component variants, arbitrary graph serialization |
| 52. Platforms | [Mobile preview builds](docs/portable.md), WebGPU and CPU PNG rendering | Hardware validation, embedded footprint and full software rendering |
| 53. Bindings | [C ABI, C++, Python, C#, LuaJIT and Node.js](bindings/README.md) | Long-lived native sessions, plugin ABI and compatibility freeze |
| 54. Benchmarks | [Matched results and stress tests](docs/engine.md#measurements) | More frameworks, real editor traces, idle power, latency and sustained memory checks |
| 55. Release | [CI, packages](docs/release.md), deterministic parser mutations and layout stress | Public API freeze, long-running fuzzing, release signing and hardware qualification. Registry upload belongs to the maintainer. |

## Library development, phases 56–72

These are scoped implementation and validation results on the development branch. Each row identifies a limit to consider before adoption.

| Phase | Available | Scope and next checks |
| --- | --- | --- |
| 56. Display lists | [Recorded fills, labels, images and clips](docs/rendering.md) | Opt-in recording. Conservative occlusion handles covered fills. |
| 57. Compositor | [Ordered GPU passes](crates/graphics/canto-compositor/src/lib.rs) share cached inputs and update alpha and bounds separately | RGBA8 or RGBA16Float layers. Presentation color management belongs to the host. |
| 58. Memory | Shared box pipelines, bounded idle runs, transient buffer recycling and indexed animation tracks | Total VRAM and zero-allocation frames remain unverified. |
| 59. Invalidation | [Class, variable, state and inline changes](crates/ui/canto-ui/src/ui/cascade.rs) | Relational selectors can scan the whole view. Compiled views retain static selector metadata. |
| 60. CSS | [Opt-in diagnostics and state selectors](CSS_SUPPORT.md) | 343 standard names plus drafts and an extension. Unsupported values can still fail. |
| 61. Layout | Local edits reuse stable layout and transform information | Full scans and reflow remain possible with parent-dependent rules. |
| 62. Text | [Mixed spans, images, links and grapheme-safe selections](docs/text-motion.md) | Apple and Noto color bitmaps, solid COLR and mixed-direction runs. Complex color paint graphs fall back. |
| 63. Input | [Capture, bubble, pointer, keyboard, focus, context and custom events](docs/runtime.md) | Single primary pointer and a fixed double-click threshold. |
| 64. Components | Lifecycle, batched bindings, keyed row scopes and cleanup | Compiled keyed XML preserves named state across snapshot rebuilds. Runtime XML remains static. |
| 65. Animation | Keyframe events, interruption, reduced motion and bounded history | Opt-in GPU endpoint interpolation. More complex animation lists use the UI clock. |
| 66. Assets | [Native decode worker, animated frames and CPU LRU](docs/rendering.md) | Progressive JPEG previews, opt-in desktop FFmpeg AVIF and GPU LRU. No implicit process launch. |
| 67. Accessibility | Runtime roles, labels, live regions, keyboard navigation and focus trapping | Native screen reader matrix and coverage for custom widgets remain open. |
| 68. Application API | [App builder](crates/ui/canto-ui/src/app.rs) accepts files, embedded views and custom painting | One native window per builder. |
| 69. Profiling | [Typed samples, memory counters and timing percentiles](crates/ui/canto-ui/src/inspector.rs) | CPU timings and instance bytes cover only part of a frame. |
| 70. Portability | Fallible adapter and window initialization, surface restoration and CI | Native recovery through repeatable initializers. Physical loss and browser recovery still require testing. |
| 71. Conformance | [Computed outcomes and incremental versus fresh layout](tests/css_conformance.rs) | A focused regression suite, with no browser-wide conformance claim. |
| 72. Production checks | [Public API pipeline](tests/runtime_pipeline.rs), GPU readbacks, doctests and package verification | A stable release requires API review, sustained device tests and distribution signing. |

## Renderer milestones 73–85

See [measurements, commands and caveats](comparisons/render/README.md). Results are local Metal observations. Performance targets remain distinct from shipped functionality.

| Phase | Implementation | Scope |
| --- | --- | --- |
| 73 | Architecture review | Rasterizer, Vello, Graphite, GPUI. No cross-engine ranking. |
| 74 | CPU encoding, fenced frame and resource profiling | GPU timestamps need valid samples from the driver. |
| 75 | [canto-render](crates/graphics/canto-render/src/lib.rs) | Independent instanced wgpu primitive backend. Canvas, graph, font and platform adapters stay in canto-canvas. |
| 76 | Sparse instance writes | Split a large dirty span around a stable center, at most two writes per [vertex stream](docs/rendering.md#inspect-instance-uploads). |
| 77 | Batching across UI and display lists | Ordered runs of 16+ compatible fills. Clips and unsupported paints retain vector fallback. |
| 78 | SDF edge and stroke specialization | Circular radii, isotropic transforms. |
| 79 | Cached graph schedules and revisions | Retain the latest output schedule. |
| 80 | Layer visibility and occlusion | Conservative visibility and eight opaque covers per clip. |
| 81 | Partial GPU compositing | One damage rectangle per retained composite. |
| 82 | Color glyph atlas | Texture pages for color glyphs alongside FemtoVG's standard text path. |
| 83 | Vector geometry and sprite batching | Eligible circles, equal-axis ellipses and rounded rects use GPU SDF. SVG files use CPU decode, shared cells and GPU quads. |
| 84 | Instanced animation strips and CSS step easing | Opt-in endpoint animation. |
| 85 | In-place alpha conversion | NEON on AArch64, bounded native parallelism for large images, scalar fallback. |

## CSS and projection work

| Phase | Verified change | Remaining scope |
| --- | --- | --- |
| 86 | Filtered nth-child selectors, specificity and rematching tests | [CSS subset](CSS_SUPPORT.md), no browser-wide parity claim |
| 87 | Sparse subtree invalidation and transactional local style updates | [CPU measurements](comparisons/style/README.md). Dynamic group discovery can still scan all nodes. |
| 88 | Inverse root plane projection and GPU UV readback | Nested planes remain affine. Arbitrary 4×4 transforms and intersecting depth surfaces remain open. |
| 89 | Radial size keywords, explicit axes and four relief borders | Circular border corners. Zero gradient radii simplify to the last stop. |
| 90 | Per-layer mask placement, intrinsic sizing, mode lists and rounded xywh clips verified by GPU readback | Axis-aligned masks with intersect composition. Existing blend modes remain unchanged. |
| 91 | [Measured consecutive Gaussian fusion](comparisons/effects/README.md) and repeated backdrop blur | Backdrop requires a readable target with no open ancestor capture. |
| 92 | Per-property keyframe segment easing and duplicate offset cascade | Local curves require UI sampling. |
| 93 | [Bounded fling and release spring](docs/text-motion.md), cancellation and touch example | Single touch in the motion editor. Physical device input requires testing. |
| 94 | [Ordered WGSL material chains](docs/rendering.md) with one submission and preflight checks | Each stage owns separate uniforms. |
| 95 | [Viewport3D](docs/graphics.md) with depth attachment, resizing, external pass and orbit demo | Host owns scene, picking and cameras. |

## Component language and tools

| Phase | Delivered | Current boundary |
| --- | --- | --- |
| 96 | [Typed props shorthand](docs/ui-language.md), identical generated Rust for expanded syntax | XML attributes use hyphenated event and binding names. |
| 97 | Repeated includes with prop remapping and instance prefixes | Local ID selectors must use final IDs. Caller slots keep their scope. |
| 98 | Interpreted reactive snapshots with typed JSON values | Data updates rebuild a snapshot. |
| 99 | [Two-way slider and checked values](docs/ui-language.md#editing-a-row) for scalar props and keyed records through native app events | Button and Slider only. |
| 100 | Conditional rendering and nested keyed identity | String lists and [typed object rows](docs/ui-language.md#typed-row-lists). Structural selectors remain restricted. |
| 101 | Inline CSS in generated and interpreted node streams | Compile-time validation uses sample sizes. |
| 102 | Root theme presets and design token overrides | Theme belongs to the whole component. |
| 103 | Responsive validation across four sizes and custom CLI sizes with data | These checks cannot prove every layout. |
| 104 | Typed reload, state preservation and retry after invalid changes | Host supplies file notifications. CLI process restarts still reset state. |
| 105 | [Compact app API](examples/compact.rs), cached matches and [paired benchmarks](comparisons/components/README.md) | Two token fixtures. Broader model comparisons remain open. |

## Professional controls

| Phase | Implemented and tested | Limits |
| --- | --- | --- |
| 106 | Bounded popup rows, cancel/commit, arrow and page keys | The caller provides the option slice. |
| 107 | Incremental lazy tree expansion and selection navigation | A branch near the beginning can still move the suffix. |
| 108 | Rectangular table selection, atomic TSV paste, edit invalidation | No formula engine. [Measurements](comparisons/widgets/README.md) cover specific edits. |
| 109 | [Native host example](examples/dock_windows.rs), transfer, merge and persistence | Host creates the windows. Drag previews are local. |
| 110 | [Property inspector](docs/widgets.md) with grouped borrowed controls | Fixed-height rows, host-managed scroll. |
| 111 | Marquee selection, group drag and visibility culling | Graph traversal still visits all nodes and edges. |
| 112 | [Curve studio](examples/curve_studio.rs) with editable, snappable timeline points and easing | Scalar channels. No multitrack sequencer. |
| 113 | [Gradient editor](docs/widgets.md) with draggable stops and RGBA sliders | Straight-channel interpolation and distinct stop positions. |
| 114 | Unicode boundary search, block indentation, undoable Markdown formatting | Source editing, no WYSIWYG document model. |
| 115 | Dense line envelopes and raw sample lookup | Equally spaced finite samples. |
| 116 | Drag threshold, scoped drop zones, file paths and multi-caret paste | Native file delivery is host-dependent. |
| 117 | Ranked palette, context menu and platform command shortcut | Gallery integration, host owns shortcuts. |
| 118 | Tab priorities, metadata retention, label and description references | Automated AccessKit checks. Native screen reader testing remains open. |

[Editor, chart and focus timing](comparisons/controls/README.md) records the benchmark inputs and limitations.

## Direct application tools

| Phase | Implemented | Limits |
| --- | --- | --- |
| 119 | JSON tree inspection with real props and viewport dimensions | Layout bounds, no transformed pixel coverage |
| 120 | Shared editor vocabulary and per-component JSON Schema | Built-in vocabulary, application extensions are host-specific |
| 121 | Machine-readable validation and non-overwriting CSS typo repair | Only unambiguous candidate property names that pass validation |
| 122 | [Direct native preview, PNG and APNG rendering](docs/components.md) | No application Rust callbacks or automatic refresh in these commands |
| 123 | Schema, isolated validation, typed components and PNG results over MCP | In-memory inputs only. No includes or project callbacks. |
| 124 | LSP buffer-aware completion, hover and prop definitions | Local XML only. |
| 125 | Preview and layout commands in a locally packaged VSIX | Extension host testing on VS Code and Cursor remains open. |
| 126 | Focused CLI documentation and generated llms-full.txt | Rebuild the CLI before regenerating. |
| 127 | PNG comparison with RGBA deltas, tolerance, changed bounds and diff image | Requires equal dimensions. |
| 128 | CLI and MCP interaction scripts | Preview model, without external application side effects. |
| 129 | Four packaged recipes with automated interaction scripts | Small local catalog. |
| 130 | [Source-length pilot](comparisons/authoring/README.md) with React, QML and Canto fixtures | Independent model trials, cost, first-pass reliability and broader framework coverage still open. |

## Studio

| Phase | Implemented | Remaining scope |
| --- | --- | --- |
| 131 | Additive marquee selection with zoom and pan mapping | Rectangular containment |
| 132 | Drop text, shapes, groups and assets with preview and undo | Primary board only |
| 133 | Font family, weights, gradient insertion and removal | Studio CSS subset |
| 134 | Collapsible nested group library | Flat runtime paint order |
| 135 | Outgoing key easing with CSS and JSON round trips | Position tracks, fixed three seconds |
| 136 | Live Inspector mapped to Design and Source | Input-transparent overlay |
| 137 | CPU counters, GPU completion fence and JSON traces | No isolated GPU timestamps |
| 138 | Save, open and extend the visual material graph | Fixed shader operations |
| 139 | Source navigation and selection by ID across edits | Studio-owned XML and CSS subset |
| 140 | [Local assistant patch review](docs/studio.md#local-ai-editing) and headless scene descriptions | External assistant supplies proposals. No embedded model provider. |

## Platform and distribution work

| Phase | Evidence from the Apple silicon checkout | Outstanding |
| --- | --- | --- |
| 141 | Five signed local bundles and three offscreen comparisons against PNG references. The [window probe](examples/window_probe.rs) presented two frames at 2×. | Developer ID signing and notarization |
| 142 | Windows GNU x86-64 desktop bins and window probe cross-checked. Mixed-DPI placement unit tests ran on macOS. | Native Windows runtime, MSVC and real mixed-monitor testing |
| 143 | Linux GNU x86-64 desktop bins and window probe cross-checked. Added X11 and Wayland CI runs. | Native Linux window manager runs pending |
| 144 | Release WASM with matching wasm-bindgen glue. Chromium software WebGPU counter input and resize passed. | Hardware and additional browser engines |
| 145 | Android arm64 NativeActivity checked, macOS simulated suspend/recreate tested. Both arm64 iOS device and simulator binaries linked and ad-hoc signed. | Android APK, simulator and physical device execution |
| 146 | C11 and C++17 ABI v2 retained session smoke with invalid handle tests | Single creating thread per handle |
| 147 | [Six-language session parity and timings](comparisons/bridge/README.md) | No cross-platform binary distribution |
| 148 | SDL3, GLFW and Bevy presented real macOS HUD frames with injected input checks | Bevy renderer texture sharing and other platforms |
| 149 | [Local versioned registry](docs/components.md#local-component-registry) with install and interaction replay | No public hosted registry |
| 150 | [Workspace package audit](docs/release.md#package-audit) and downstream consumer | Stable API review, supported device matrix and maintainer publication |

## Renderer comparisons and backend decisions

See the [measurements and reproduction commands](comparisons/lead/README.md). All hardware timings here are from one Apple M4 Max.

| Phase | Evidence | Limits |
| --- | --- | --- |
| 151 | Vello GPU and Skia Graphite with rotated Canto and egui paths | Rounded tile cases |
| 152 | GPUI and Rasterizer Metal comparisons | Renderer scope |
| 153 | Qt Quick, Slint and separate Flutter readback | Separate process runs and copy costs |
| 154 | Workbench, list and Studio traces | Canto applications only |
| 155 | 100,000 visible boxes and two animation paths | GPU keyframes cover a subset |
| 156 | Reduced retained CPU capacity and redundant filtered frames | Process counters on macOS |
| 157 | Standalone wgpu primitive probe | Offscreen completion |
| 158 | Direct Metal experiment with byte comparisons | Production stays on wgpu |
| 159 | Explicit Vulkan and DX12 selection and Linux CI probe | Hardware runs pending, direct implementations deferred |
| 160 | Validated local comparison tables and backend decision | Further devices and mixed application measurements needed |

## Workspace and editing

| Phase | Shipped on main | Verification and limits |
| --- | --- | --- |
| 161 | LF inputs for the record fixture and corrected rustdoc range | Verify Windows checkout and rustdoc in [Actions](https://github.com/srktnc/canto-canvas/actions). |
| 162–163 | Dependency inventory, shared package metadata and version policy | [Migration probes](comparisons/workspace/README.md) use a warm cache. |
| 164–168 | Foundation, graphics, CSS, layout, animation, image decoding and typography packages | See [package dependencies](docs/workspace.md). |
| 169–172 | Event routing, state, widgets, window services and standalone UI compiler | The facade owns the UI tree. |
| 173–175 | Separate Studio, CLI, MCP, editor, terminal, audio and 3D packages, consumer audit | [Release checks](docs/release.md) exclude private packages. |
| 176 | Isolated build, memory, size and paired render measurements | Results are specific to the workload and adapter. |
| After 176 | [Static replay and labels](comparisons/replay/README.md), [incremental edits](comparisons/dynamic/README.md), [indexed documents and retained rows](comparisons/dynamic/retained.md) | Offscreen samples exclude presentation. |

Older phase tables describe the revision at each milestone. Later entries supersede earlier limits. Stable qualification remains open.

## Qualification work, phases 177–226

The current decision is **hold stable 1.0**. See [qualification evidence](docs/qualification.md)
for the remaining platform, API and distribution checks. Development stays on
the RC version until a release is approved.

| Phase | Implemented or exercised | Limit |
| --- | --- | --- |
| 177–179 | Coalesced CI runs, refreshed migration history, [release baselines](comparisons/qualification/README.md) | Check the actual pushed revision in Actions. |
| 180–181 | [Window input and presentation probe](examples/present_probe.rs) with optional completion fence | Measures queue return. Screen scanout and physical input latency need separate instrumentation. |
| 182–186 | Mixed fills and fixed-face labels, aligned row scrolling, local selector rematching, resource cycling and paired rechecks | General mixed lists, variable custom faces, partial scroll and complex selector chains can use fallback paths. Some control p95 times increased. |
| 187–191 | [Chromium cases](tests/chromium_geometry.json), edge inheritance, nested scroll, subgrid sizing, table captions and spans | Single-track subgrid contributions. Collapsed spacing has no border conflict resolution. |
| 192–196 | [345 CSS names](CSS_SUPPORT.md), sideways writing, RTL alignment, masks, filter references, focus transitions, scroll axes, GPU easing and [projective mapping](crates/ui/canto-ui/src/ui/projection.rs) | Sideways glyphs, a single shadow, uniform border and paint-space sizing. Nested projective rendering requires an explicit host texture. |
| 197–200 | Widget targets, frozen grid pages, grouped tree changes and [native dock transfer](examples/dock_windows.rs) | Host provides accessibility roles. Cross-window drag exercised with simulated events. |
| 201–206 | Multi-object inspection, indexed graphs, curve tracks, terminal screen/search, revision-aware edits and [rich text](examples/rich_text.rs) | [Control timings](comparisons/controls/README.md) cover specific workloads. The host owns LSP transport. Rich editing targets a single styled paragraph. |
| 207–209 | [Layout, frame, resource and dependency inspection](docs/inspection.md) | GPU pass times require valid host timestamps. |
| 210–212 | Live CLI preview, cross-buffer IDs, stylesheet diagnostics and [extension host checks](editors/vscode/README.md) | VS Code tested. Cursor remains unverified. |
| 213–216 | Explicit MCP file sets, visual comparisons, Studio patch validation and [independent local model trials](comparisons/authoring/README.md) | Nine independent responses, static review only. Fixture reliability and model-generated interaction success are separate questions. |
| 217–222 | MSVC and Linux cross-checks, Mac Metal, WebKit and Chrome WebGPU, mobile builds and [screen reader fixture](examples/reader_probe.rs) | Native device, compositor, mixed display and spoken feedback runs remain open. |
| 223–226 | Differential mutations, RC2 import checks, C session parity, package inspection and release review | Hold publication until [release criteria](docs/qualification.md) are met. |

## Modular workspace, phases 227–246

The [workspace map](docs/workspace.md) lists import choices and package edges. Each phase includes an [offscreen release sweep](comparisons/modular/README.md).

| Phase | Delivered |
| --- | --- |
| 227 | Foundation and facade dependency guards and a 30-package baseline |
| 228 | Window-independent wgpu device and target requirements in canto-rhi |
| 229 | Atlas packing, placement and pixel gutters |
| 230 | Shared SVG rasterization and glyph outlines |
| 231 | Command matching and undo history |
| 232 | Dock layouts and transfers |
| 233 | Virtual grids and tree selection |
| 234 | Node graphs and spatial indexing |
| 235 | Shared panel interface for curve and color editors |
| 236 | Independent template parser and Rust code generator |
| 237 | Language server protocol helpers and syntax analysis |
| 238 | [RJX single-component preview](crates/language/canto-rjx/README.md) |
| 239 | IME composition and clipboard adapters |
| 240 | Native editor view and reusable mixed text painting |
| 241 | Control panels, navigation behavior and form validation |
| 242 | Tokens, icons and optional shadcn/ui stylesheet pack |
| 243 | Spatial picking, CSS resolution helpers and accessibility role mapping |
| 244 | Native engine in canto-ui with existing public paths via canto-canvas |
| 245 | Selectable core, render, docking, UI, widgets and editor builds |
| 246 | Isolated build matrix, integration lockfiles, compatibility and package checks |

These boundaries preserve the native wgpu path. The UI tree still owns cascade application, layout orchestration and host adapters. The preview grammar and platform qualification limits above still apply.

## Development cycle 247–306

See the [measurements and methodology](comparisons/next/README.md) and
[release decision](docs/qualification.md). The table records the implemented
scope per phase. Remaining platform and language limits still apply.

| Phase | Work delivered |
| --- | --- |
| 247 | Avoid duplicate branch and PR builds and check exact revision qualification |
| 248 | Schedule multiple graph outputs with a single traversal of shared inputs |
| 249 | Split distant composite damage into bounded disjoint redraws |
| 250 | Reject offscreen box instances with conservative transformed extents on GPU |
| 251 | Cache immutable shader draw commands in render bundles |
| 252 | Allocate color glyph slots independently of the vector renderer |
| 253 | Batch adjacent label colors without reordering glyphs |
| 254 | Record independent display commands on bounded workers in paint order |
| 255 | Reserve staging and worker capacities before large scene builds |
| 256 | Compare six local renderer paths with separate Flutter readback timings |
| 257 | Type check RJX scalar expressions before Rust emission |
| 258 | Generate typed component state and property defaults |
| 259 | Lower RJX boolean if and else branches to conditional native nodes |
| 260 | Route typed keyed loops through the native list identity checks |
| 261 | Compose named RJX components from explicit source sets |
| 262 | Generate event dispatch for typed state assignments and named click methods |
| 263 | Combine external and inline RJX styles and test compiled counter dispatch |
| 264 | Poll RJX and styles with retryable last-good generation and host installation |
| 265 | Recognize RJX files, complete fields and report diagnostics in the language server |
| 266 | Validate generated RJX with JSON diagnostics and end-to-end compiler tests |
| 267 | Expand native viewport units and check retained resizing |
| 268 | Support implicit grid tracks and dense flow on either axis |
| 269 | Evaluate custom property presence and equality in parent style queries |
| 270 | Resolve nesting anchors in functional selectors under a bounded token budget |
| 271 | Roll back flex, gap, grid placement and alignment longhands across cascade layers |
| 272 | Resolve independent mask boxes and subtraction clips per layer |
| 273 | Lower signed axis rotations and planar matrix3d into existing projection and hit testing |
| 274 | Cycle background origin and clipping independently across blend layers |
| 275 | Select self, root and nearest scroll sources independently for each animation |
| 276 | Compare fifteen native geometry cases against freshly captured Chrome output |
| 277 | Expose headless roving focus that skips hidden and disabled entries |
| 278 | Add shadcn tabs, focus states, alerts, badges and separators |
| 279 | Preview permission-checked tab drops without mutating the workspace |
| 280 | Apply atomic stable-ID grid batches with one view rebuild |
| 281 | Reveal stable tree IDs through collapsed folder paths |
| 282 | Edit multiple rich paragraph spans in one validated history step |
| 283 | Toggle line comments on Unicode selections as one edit |
| 284 | Insert isolated nodes into wires and detach inputs atomically |
| 285 | Resolve mixed inspector values with explicit stale selection errors |
| 286 | Quantize timeline keys to frames with collision detection and rollback |
| 287 | Preserve aspect ratio during Shift resize in Studio |
| 288 | Reorder Studio layers by drag and drop with an undo checkpoint |
| 289 | Navigate nested groups while preserving the primary layer |
| 290 | Add typed appearance transfer to the design inspector |
| 291 | Navigate exact CSS property values for the selected preview layer |
| 292 | Export validated static RJX posters from Studio designs |
| 293 | Synchronize design selection and source caret by layer ID on F7 |
| 294 | Inspect overflow across responsive artboards and jump to the next affected preview |
| 295 | Summarize fenced frame budgets in Studio and exported traces |
| 296 | Load declarative Studio commands with validated preview and undo |
| 297 | Check desktop window and adapter probes and record cross-target evidence |
| 298 | Select the correct Apple SDK for Orbit builds and record Android and iOS checks |
| 299 | Exercise WebGPU on Chrome Metal and Chromium SwiftShader with input and resize |
| 300 | Expose tree and grid roles, selected state and heading depth to assistive hosts |
| 301 | Check post-drop CPU and backend resources across thirty four-editor cycles |
| 302 | Stress ten thousand Unicode edits with newline and history churn |
| 303 | Check host method signatures alongside RC imports and feature boundaries |
| 304 | Publishable guide navigation for RJX and modular imports with validated font assets |
| 305 | Audit packaged RJX compilation in an isolated revision-specific downstream build |
| 306 | Record combined release evidence and reserve stable publication for sign-off |

## Development cycle 307–386

The table lists the scope delivered in each numbered commit. Some items
are experiments or partial implementations. Stable 1.0 remains on hold.

[Renderer and text](comparisons/render3/README.md) · [CSS](comparisons/css3/README.md) · [RJX](comparisons/rjx2/README.md) · [shadcn](comparisons/design3/README.md) · [Professional tools](comparisons/pro3/README.md) · [Studio and MCP](comparisons/studio3/README.md) · [Qualification](comparisons/platform3/README.md)

| Phase | Implementation or verification |
| --- | --- |
| 307 | Use a bounded reproducible render probe and manual CI profile |
| 308 | Record CPU submission, completion waits and optional GPU timestamps per frame |
| 309 | Coalesce unsent UI snapshots through a bounded render-thread mailbox |
| 310 | Prepare independent document trees in bounded ordered layout workers |
| 311 | Add an opt-in GPU-resident ordered indirect solid quad batch |
| 312 | Compact ordered visible tile indices and indirect counts on the GPU |
| 313 | Trim idle GPU buffers and pooled textures under host memory pressure |
| 314 | Bound the box pipeline cache across simultaneous RGBA, BGRA and HDR targets |
| 315 | Support deadline pacing and missed-slot recovery in presentation probes |
| 316 | Repeat six-engine Metal reference with separate Flutter readback |
| 317 | Shape directional runs and rasterize outline coverage independently of FemtoVG |
| 318 | Select fallback faces per grapheme and reorder directional runs |
| 319 | Bound per-face shaped runs and avoid allocations on cache hits |
| 320 | Render repeated outline glyphs in one instanced R8 coverage pass |
| 321 | Prototype bounded multi-channel distance generation from font outlines |
| 322 | Validate OpenType variable axes for consistent shaping and coverage |
| 323 | Check bidi cluster offsets and report missing glyphs across local language faces |
| 324 | Copy fragmented documents by byte range without forcing flat snapshots |
| 325 | Preview rich-text IME composition with grapheme-checked cursor ranges |
| 326 | Compare alternating release text paths and verify ordered indirect output |
| 327 | Compute custom property aliases before descendants override their inputs |
| 328 | Parse safety modifiers independently on both place shorthand axes |
| 329 | Resolve named style queries against the nearest matching ancestor |
| 330 | Group nested parent lists for maximum specificity and repeated anchors |
| 331 | Preserve min-content word widths for emergency wrapping |
| 332 | Parse border image source, dimensions and repeat groups in any valid order |
| 333 | Compile SVG SourceAlpha and linear component transfers into bounded filter passes |
| 334 | Decompose arbitrary rotate3d directions into shared nested and GPU plane coordinates |
| 335 | Compose additive affine and opacity tracks in CSS animation lists |
| 336 | Compare 19 layouts with Chrome and record CSS engine support limits |
| 337 | Parse bounded typed expression trees with precedence and grouped operations |
| 338 | Generate typed struct and enum properties and indexed Vec record inputs |
| 339 | Evaluate ordered typed computed fields once per reconciliation |
| 340 | Validate two-way slider and checkbox bindings and lower to native sync and update |
| 341 | Generate explicit idempotent mount and unmount transitions for stateful components |
| 342 | Project named and default children into scoped component slots |
| 343 | Generate typed asynchronous resources with cancellation and a compiled Inbox fixture |
| 344 | Watch named RJX child files and install validated component revisions atomically |
| 345 | Navigate type, method, resource and computed declarations with UTF-16 diagnostics |
| 346 | Measure RJX token budgets against generated Rust and document the typed subset |
| 347 | Model disclosure focus and keyboard choices independently of paint |
| 348 | Expose matching native and declarative semantic colors |
| 349 | Compose light, dark and custom palettes with application styles |
| 350 | Build escaped button, checkbox, switch and editor slot markup |
| 351 | Add dialog, sheet, popover and tooltip surfaces with dismissal targets |
| 352 | Share stable filtered options between selects, comboboxes and command menus |
| 353 | Generate Gregorian date pickers with weekday alignment and native slider slots |
| 354 | Add selected tabs, expandable rows and cyclic carousel navigation |
| 355 | Generate accessible notifications, bounded loading placeholders and progress meters |
| 356 | Exercise shadcn controls in a native interactive planner and accessibility gallery |
| 357 | Clamp floating panels to resized workspaces with minimum dimensions |
| 358 | Move grouped dock tabs between host windows transactionally |
| 359 | Save and restore workspaces by stable panel keys across reordered registries |
| 360 | Route normalized application shortcuts through scoped command IDs |
| 361 | Stage multi-object edits as rollback-safe undo transactions |
| 362 | Validate typed inspector preset and reset operations |
| 363 | Pick topmost graph nodes directly from indexed buckets without scratch allocations |
| 364 | Duplicate selected timeline keys at the playhead as one validated operation |
| 365 | Resolve statically linked plugin dependencies before installing typed services |
| 366 | Stress mixed workspace persistence, navigation, selection and undo with 50k graph nodes |
| 367 | Apply shadcn chrome to Studio and edit linked semantic fills with T |
| 368 | Distribute selected layers with equal edge gaps while preserving motion offsets |
| 369 | Create live horizontal and vertical stacks in a single undo transaction |
| 370 | Insert grouped shadcn button, badge and alert layer templates |
| 371 | Step selected CSS lengths and percentages with live source preview |
| 372 | Reopen static RJX posters for visual editing and round-trip export |
| 373 | Plot live Studio encode and GPU fence history against the frame budget |
| 374 | Expose paginated semantic tree outlines through MCP |
| 375 | Build and edit MCP recipe previews with transactional installation |
| 376 | Gate MCP preview installation on pixel budgets and refresh Studio shadcn references |
| 377 | Validate Windows MSVC host imports and record DX12 runtime gap |
| 378 | Cross-check Linux surface and adapter probes for Vulkan hosts |
| 379 | Measure Metal and two 2x macOS surface frames on the available display |
| 380 | Verify the shadcn Orbit application for Android arm64 |
| 381 | Verify iOS simulator and device builds and local signatures |
| 382 | Measure three Chrome Metal and three SwiftShader WebGPU interactions |
| 383 | Patch both zbus branches and zvariant and record dependency scans and 60 editor cycles |
| 384 | Verify public native theme contracts and refresh downstream lockfiles |
| 385 | Check staged guide assets and verify native themes, typed RJX and GPU sources in archives |
| 386 | Evaluate the release candidate against platform, API and performance checks |
