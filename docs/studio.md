# Canto Studio 3.0

![Canto Studio editing a layered postcard](studio.png)

Run from the checkout with a current stable Rust toolchain, the desktop feature and a compatible GPU.

```sh
cargo run --release --features desktop --bin canto-studio
```

The editor opens an animated 640 × 420 postcard. Its artboard renders the same Canto XML and CSS that the editor exports. Choose **480 px** to check a narrow layout. Return to **640 px** for direct manipulation. Use **Preview** or **P** to hide panels and **Escape** to return.

## Design controls

| Task | Gesture |
| --- | --- |
| Zoom | Scroll over the canvas to zoom around the pointer. Use **+** and **−** to zoom at the viewport center. Click the zoom percentage or press **0** to fit. |
| Pan | Drag with the middle button or hold **Alt/Option** while dragging. |
| Select | Click a layer on the board or in the list. For overlapping polygons use the list. Picking uses rectangular bounds. Scroll the left column for additional layers. |
| Multi-select | On the design board, hold Cmd or Ctrl and drag a marquee to select fully enclosed visible layers. Add Shift to extend. Escape cancels. Shift-click to include or exclude a layer. Drag a member to move the selection together. Escape keeps just the primary layer. |
| Group | Click **Group** or press **G** to wrap the selection and any groups it touches. Use **Shift G** to ungroup. Groups can nest eight levels deep. |
| Edit a group | Click a layer name to edit one child. Click its **G** badge to select the innermost group. Click a group in **Library** to select it at any depth. |
| Linked appearance | Press **L** to duplicate selected layers with linked styling. Each pair shares fill, opacity, corners, shadow, clip path and typography. Edit either copy to change both. The inspector shows the link number. **Shift L** detaches selected copies. |
| Reuse | Open **Library** and click **+** beside a group or imported image. A group copy gets independent layers, animation keys and layout. Library groups live on the canvas. |
| Move | Drag, or nudge with arrows. Hold Shift for ten-pixel steps. On animated layers this updates the current position key. **Snap on** aligns the selection’s edges and center to the board and visible layers within four screen pixels. Mint guides mark the match. |
| Align | In Design the six icons align the left, horizontal center, right, top, vertical center and bottom. A single layer aligns to the board. Multiple layers align to their combined bounds. |
| Stack | For a temporary selection, drag **Gap** then click **Row** or **Column** for one-time placement in spatial order. For a group without subgroups, these buttons enable auto layout. The first layer in source order anchors the stack. Resize a member or scrub **Gap** to reflow. Click the active direction again to release. |
| Resize and inspect | Drag the primary layer's lower-right handle or scrub a number horizontally. The six fields control X, Y, width, height, corner radius or text size, and opacity. |
| Edit | Choose a color swatch for all selected non-image layers. Select a single text layer to type. Use **+ Text**, **+ Shape** or **Import PNG / SVG** to add a layer. |
| Organize | Forward, Backward, Duplicate and Delete act on the selection. The eye toggles a single layer. A document must contain 1–128 layers. |
| Undo | Use the toolbar, **Cmd/Ctrl Z** or **Cmd/Ctrl Shift Z**. One drag or grouped operation is a single history step. History holds 64 steps. |

## Boards and constraints

In **Boards**, click **+ Board** to copy the current size. Scrub **W** or **H** to resize. The first board defines the design dimensions and exported component size. Up to seven additional sizes preview the same content. Use the toolbar width button to cycle through them. Canvas editing uses the first board.

Click the **px** or **%** chip beside X, Y, W or H to switch that dimension between fixed pixels and a proportion of the board. The setting applies to the selection. For example, set W to px and leave X as a percentage to preserve width while moving proportionally. On animated layers the constraint applies to the base position and key offsets remain in pixels. Studio computes auto layout at design time and exports explicit CSS positions. Artboard sizes do not generate media queries.

## Shape and paint

Choose **Style** on a box. Pick Box, Pill, Tri or Kite. Drag polygon points on the canvas, or click a node then **+ Node** to split the following edge or **− Node** to remove the point. Handles support 3–128 percentage-based vertices, including unitless zero.

Click **+ Gradient** or edit an existing linear gradient. Select a stop, choose a swatch below it, and scrub **Angle**. **Use solid** retains the selected color. Use the small + and − buttons to insert or remove stops. Text layers expose family and weight in the Style tab. The visual controls support two to six hex stops with optional percentage positions and an angle in degrees. Edit other gradient forms in Source. A Design swatch replaces the entire fill.

Apply **Soft** or **Deep** shadow, then scrub **X**, **Y** and **Blur**. **None** clears it. Source accepts additional runtime-supported box shadows.

## Timeline

Each layer has a position track over three seconds at 10 ms resolution. Click the ruler to scrub, or use Home and End. The track shows the primary layer. **K** toggles position keys at the current time across the selection. Click a diamond to select it, then drag horizontally to retime that key. Dropping on an occupied time keeps the existing key. Use **[** and **]** or the transport arrows to step to adjacent keys. Press Space to play. The speed button cycles between 1×, 2× and 0.5× during preview. Drag either colored control on the easing graph to edit a cubic Bézier curve. Both axes stay within 0–1. **Linear** resets the curve and **Ease** selects a smooth ease-in-out. The curve defaults to the whole track. Select a key before the loop end and press **S** or click **Easing** above the curve buttons to give its outgoing segment a separate curve. The label changes to **Segment**. Toggle again to restore inheritance. A local curve moves with its key and is exported as animation-timing-function. Export always uses the three-second loop.

## Live source editing

![Canto Studio split CSS editor and native artboard preview](studio-source.png)

Choose **Source** or press **E**. Switch between the **view.ui** and **style.css** tabs, edit the code and watch the native preview. For example, change the sun's `50%` key to `transform: translate(0px, -62px);` and click Play. Invalid edits display a message and leave the last valid preview visible. **Apply** or **Cmd/Ctrl Enter** commits a valid draft as one undo step. **Cancel** or **Escape** discards it. Click a visible element in the source preview to select the XML element and its CSS selector in their respective tabs. Apply preserves the selected ID across reordering. Editing never writes back to the original files. Use Export to save a new bundle.

## Rust bindings

Select a single layer and open **Rust**. Choose the binding kind, type its name, then **Apply**. The Canto compiler checks the component before committing the change. For example, select Headline, choose **String** and enter `title`. Set the generated `Props.title` field when rendering. **Clear** removes a binding.

| Kind | Input | Exported component |
| --- | --- | --- |
| String, i32, f32 | Text | Interpolate a typed prop as the layer text |
| Visible | Any layer | Show the layer when a Boolean prop is true |
| Click | Text | Button with an event variant such as `Open` |
| Toggle | Text | Button bound to a Boolean prop |
| Slider | Box | Slider bound to a normalized f32 prop |

The canvas and `view.ui` retain the sample content. The compiled Postcard component substitutes live controls or data. Use lower-case initial letters for prop names and upper-case for event variants. Each layer can have one binding. Multiple layers may share a prop of the same type. See [the application guide](application.md#two-way-bindings-in-compiled-views) for the host update loop.

## Open and export

Open a trusted `.canto`, `.ui` or `.css` document with **Open** or drop it onto the window. Export current work first because opening replaces the document. The importer first looks for a sibling with the same stem, then falls back to `view.ui` or `style.css`.

Linked layers keep their own text, asset, position, size, animation, visibility and bindings. A linked copy of a group pairs corresponding layers. Adding a new child later affects only its own group. Normal Duplicate creates independent copies.

Studio stores a layered scene with group paths. Runtime elements remain flat to preserve stacking order. The full runtime accepts more CSS than the visual editor. Unsupported rules, properties, nested views, duplicate declarations and invalid bindings are rejected. The editor emits canonical formatting and generated animation names. Use the original files for comments and authoring metadata.

- A `Window` contains `Box`, `Text` and `Image` children with unique simple IDs. The optional `data-name` stores the layer name. Optional `data-group` and `data-bind` attributes preserve group paths and Rust bindings. An optional positive `data-link` number connects matching layer types and appearances. When editing source, change the styling of every linked layer together or remove the attribute to detach. The root stores sizes and layout metadata in `data-boards` and `data-stacks`. Every child has a corresponding ID rule. The root uses relative positioning, hidden overflow and a background.
- Each child needs absolute positioning and explicit left, top, width and height. Use px or percentages. Percentages remain relative on preview boards. Layers support opacity, a uniform pixel radius, clip-path and `display: none` for hidden layers.
- A box supports a solid or gradient background. Text uses trimmed literal content, color, pixel font size, numeric font weight, and serif or sans-serif. An image uses `src="asset0"` through `asset127` and `object-fit: cover`. Keep the numbered files contiguous beside the source.
- Position animation uses one named three-second infinite track with linear or cubic Bézier easing per animated layer. Stops contain `transform: translate(x, y)` with pixel offsets from the base position. Arbitrary style cascades, shared animation tracks, component variants with structural updates, shader graphs and general nested runtime XML remain outside this editor.

Click **Export** and choose a parent folder. Studio creates a new Postcard folder with a numeric suffix if necessary.

| File | Use |
| --- | --- |
| `scene.canto` | Editable JSON model, including groups, layouts, bindings and animation keys |
| `view.ui` and `style.css` | Flat Canto view for runtime use and reimport |
| `Postcard.ui` and `Postcard.css` | Component fragment with a slot and typed bindings |
| `postcard.rs` | Rust generated by Canto’s component compiler |
| `assetN.png` or `assetN.svg` | Register bytes with your canvas as `assetN` before drawing |

## Edit the Vector HUD

Open the [Vector race display](../apps/canto-studio/scenes/Vector.ui) with its [paired stylesheet](../apps/canto-studio/scenes/Vector.css). The scene contains 28 editable layers, including an animated interceptor, course marker and boost meter. In the layer list choose Interceptor, press **]** to visit its middle key, then reposition the hull. Shift-select the cockpit, exhaust, haze and stripe to move all parts together. The values on the HUD are design content.

```sh
cargo run --features desktop --bin canto-studio -- --open apps/canto-studio/scenes/Vector.ui
cargo run --features desktop --bin canto-studio -- --open apps/canto-studio/scenes/Vector.css --snapshot target/vector.png
cargo run --features desktop --bin canto-studio -- --source --snapshot target/source.png
cargo run --features desktop --bin canto-studio -- --export target/new-postcard
cargo run --features desktop --bin canto-studio -- --open target/new-postcard/view.ui --export target/reopened
```

Export folders must be new. Snapshot mode captures the editor at 1280 × 824. Opening a file on the command line uses the same importer as the window.

## Material graph and independent documents

![A live shader preview and editable material nodes](material-graph.png)

Run `cargo run --features desktop --bin canto-studio -- --graph`. Connect an orange output to a blue input. Drag node bodies to move them and empty space to pan. Click a blue port to remove its connection. Scroll to zoom. **R** resets the graph. **E** writes the last valid WGSL shade function to a new file for `Shader::new`. Invalid chains leave the previous preview running. Use **1–6** to insert Ripple, Embers, Iris, Invert, Mono or Posterize at the pointer. Delete removes selected nodes except Output. **S** saves graph JSON to a new file and **O** opens it. Only the fixed operations produce shader code. Graphs store up to 128 nodes, positions and their incoming links. Open a connected graph from the command line with `--graph --open apps/canto-studio/scenes/Prism.json`.

Pass `--open FILE` several times to open up to eight independent documents with their own windows, assets, selection and undo history. Export each separately. Board sizes within one document still share its layer tree. Snapshot and export accept a single input.

![Prism shader graph with four connected operations](studio-prism.png)

## Direct insertion and hierarchy

On the first board, drag **+ Text**, **+ Shape** or the plus button for a Library asset or group onto the canvas. The mint outline shows the placement under zoom and pan. Release outside the board or press Escape to cancel. Clicking still inserts at the default position. A group copy translates all position keys by the same amount. Undo removes the copy in one step.

Library displays nested groups, individual layers and imported assets. Click the disclosure button to fold a branch, the group label to select its members, or a child to edit it individually. Hierarchy changes do not reorder the flat drawing list.

## Inspection and measurement

Press **F1** to toggle inspection. In Design or Source, move the pointer over the board for computed declarations and outlines. **F2** switches to counters and enables a synchronous GPU completion fence for measurement. It can change the measured frame rate. **F3** writes the recent samples to a new JSON file. No trace is uploaded. Studio records event categories without typed text.

```sh
cargo run --release --features desktop --bin canto-studio -- --inspect --snapshot target/inspect.png
cargo run --release --features desktop --bin canto-studio -- --trace target/trace.json
```

See [measurement boundaries](../comparisons/studio/README.md). The GPU completion measurement includes CPU work. Instance counters cover the accelerated box path. They exclude FemtoVG drawing.

## Local AI editing

![Nightfall scene created with the example patch](studio-evening.png)

Use an assistant with access to your checkout to read the scene description and propose a JSON array of edits. Studio itself makes no model calls. Review the patch before using it. Drag a `.patch.json` file into Design to stage a draft, then choose Apply or Cancel. An invalid operation rejects the entire proposal. The CLI applies a patch to the in-memory document before rendering or exporting into a new folder.

```sh
cargo build --locked --features desktop --bin canto-studio
target/debug/canto-studio --describe
target/debug/canto-studio --patch apps/canto-studio/scenes/Evening.patch.json --snapshot target/nightfall.png
target/debug/canto-studio --patch apps/canto-studio/scenes/Evening.patch.json --export target/nightfall
```

For an existing scene add `--open scene.canto`. Use the IDs from that revision. A patch is a JSON array of 1–256 operations, at most 1 MiB. Every operation requires op and id. See [Evening.patch.json](../apps/canto-studio/scenes/Evening.patch.json).

| op | Additional fields |
| --- | --- |
| text | text, a literal string on a text layer |
| fill | color, #RRGGBB or #RRGGBBAA for a non-image layer |
| opacity | value in [0,1] |
| visible | visible, a boolean |
| geometry | rect, an array of x, y, width and height in logical pixels |
| key | time in centiseconds (0–300) and at as an x/y pair |
| add | A new ID, rect and color. Optional text creates a text layer. |

Existing live stacks still reflow. Linked layers share appearance edits. Inputs must survive Studio source validation. This interface does not run scripts, issue shell commands, or load new assets from patch fields.

To inspect a proposal without opening a window, run
`target/debug/canto-studio --describe --patch apps/canto-studio/scenes/Evening.patch.json`.
The JSON includes per-layer changes, old and new field values, additions and
validated board sizes. Linked appearance updates and stack reflow appear in
the resulting changes. A patch that produces no changes is rejected. Dragging
a patch into Design selects the first affected layer for review. Editing the
draft clears the original summary. Apply creates one undo checkpoint.

## Advanced authoring

Hold Shift while dragging the resize handle to preserve the starting aspect ratio. Both dimensions remain at least eight board units.

Drag a layer name onto another row in the flat layer list to take its stack position. The outlined row shows the destination. Dropping outside the list or pressing Escape cancels the drag. Group membership is preserved.

Alt+Up expands selection to the nearest containing group. Alt+Down descends toward the original primary layer. Navigation expands the corresponding branch without adding history entries.

F4 samples the primary layer’s appearance. F5 applies it to the entire selection as one undoable edit. Text, image and shape layers require a matching source kind. Position, content, links and animation keys stay intact.

In Source, click an element in the preview. F6 selects the next CSS value in its ID rule and wraps at the end. Type to replace the selected value. Invalid drafts keep the last valid preview.

Run `cargo run -p canto-studio --features desktop -- --export-rjx Postcard.rjx` for a compiler-checked, static poster at time zero. Optionally add `--open scene.canto` and `--patch edits.patch.json`. The new file includes typed properties, event attributes and scoped CSS. The host must register named images. The XML and CSS bundle remains the animated format with slots. Existing files are never replaced.

F7 in Design opens Source at the selected layer. In a valid draft place the caret inside an XML layer or a CSS ID rule and press F7 to apply the draft and select that same layer in Design. Invalid drafts remain open.

F8 checks base layout boxes against all artboards and displays the next board with overflow. The status shows the affected count. Hidden layers are ignored. This geometry check excludes animation, shadows and text overhang.

In Design press F2 to sample, then F9 to see completion p95 and missed 60/120 Hz budgets. Exported traces include `fenced_budget` with missing samples and peak upload bytes. The fence includes host scheduling and does not isolate GPU execution.

## Local command plugins

Start with `cargo run -p canto-studio --features desktop -- --plugin apps/canto-studio/plugins/dim.json`. Select one or more layers, then press F10 to preview the current command in Source. Apply commits a single undo step and Escape discards the preview. Shift+F10 cycles through loaded commands. Pass `--plugin` up to eight times.

The [example](../apps/canto-studio/plugins/dim.json) shows the version 1 data format. Each command has a unique identifier of at most 48 bytes and up to 32 edits targeting `$selected`. Studio expands every edit for each selected layer. Use the existing patch operations for text, fill, opacity, visibility, geometry or animation keys. The regular patch validator rejects incompatible edits before previewing. Documents are limited to 64 KiB and expansion to 256 edits. Plugins cannot load native code or scripts.

## shadcn editing and layout

Studio draws its chrome using the dark Canto shadcn tokens. Document colors
remain editable independently. In Design, with focus outside the text editor,
use these keys.

| Keys | Effect |
| --- | --- |
| **1**, **2**, **3** | Insert a button, badge or alert as two editable grouped layers. They are design templates without runtime actions. |
| **T** | Cycle primary, secondary, success, danger, background and card colors for the selection and its linked instances. |
| **D**, **Shift D** | Distribute three or more free layers horizontally or vertically with equal edge gaps. The outer layers stay in place. |
| **A**, **Shift A** | Wrap ungrouped layers in a horizontal or vertical live stack in one undo step. |
| **F2** | Inspect recent frame cost. The graph shows elapsed time before the fence and time blocked on completion. Pink wait segments identify missed 60 Hz deadlines. Scheduling is included in fence time. |

In Source mode press **F6** to select a CSS value, then **Alt ↑** or **Alt ↓**
to change a number, px length or percentage point. Add Shift for steps of ten.
The draft validates after each change. Apply and Cancel retain their existing behavior.

For a static, unbound poster, export and reopen it in Studio with

```sh
cargo run -p canto-studio --features desktop -- --export-rjx target/Postcard.rjx
cargo run -p canto-studio --features desktop -- --open target/Postcard.rjx
```

The importer expects the Studio Postcard format, including its class names and
section delimiters. It retains the primary artboard and the appearance at time zero.
Typed properties, application logic and arbitrary RJX components are outside this
import subset. Save the original project for animation and additional artboards.

## MCP editing and visual checks

`canto_outline` returns a page of nodes with parent indices, identifiers, labels,
roles and input hints. Supply `start` and `limit` (1–128) and use the returned
`next` index for subsequent pages. Labels are truncated to 120 characters.

`canto_build` accepts the current source `revision` and either a packaged
`recipe` or an inline `ui` and `css` pair. It validates up to 32 literal edits,
each matching exactly once, in a separate session. The result contains the edited
source and preview geometry. The following request previews a changed example.

```json
{
  "revision": 0,
  "recipe": "mixer",
  "edits": [{"field": "ui", "from": "Studio output", "to": "Monitor"}]
}
```

Set `install` to true to replace the in-memory view, including its initial props.
This resets interactive state. To reject unintended visual changes, first use
`canto_report` with `visual` set to `record` on the source view. Then pass
`maxChanged` to `canto_build` at the same dimensions. The comparison counts
pixels with any channel change. If the budget is exceeded the response includes
the tile differences and `installed: false`. No files are written. See the
[authoring probes](../comparisons/studio3/README.md) for timing scope.
