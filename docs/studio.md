# Canto Studio 2.0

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
| Group selection | Shift-click to include or exclude a layer. Drag a member to move the selection together. Escape keeps just the primary layer. The group is temporary. |
| Move | Drag, or nudge with arrows. Hold Shift for ten-pixel steps. On animated layers this updates the current position key. |
| Align | In Design the six icons align the left, horizontal center, right, top, vertical center and bottom. A single layer aligns to the board. Multiple layers align to their combined bounds. |
| Stack | Select at least two layers. Drag **Gap** horizontally, then click **Row** or **Column**. Objects stack from the current upper-left corner in spatial order. This writes positions once. |
| Resize and inspect | Drag the primary layer's lower-right handle or scrub a number horizontally. The six fields control X, Y, width, height, corner radius or text size, and opacity. |
| Edit | Choose a color swatch for all selected non-image layers. Select a single text layer to type. Use **+ Text**, **+ Shape** or **Import PNG / SVG** to add a layer. |
| Organize | Forward, Backward, Duplicate and Delete act on the selection. The eye toggles a single layer. A document must contain 1–128 layers. |
| Undo | Use the toolbar, **Cmd/Ctrl Z** or **Cmd/Ctrl Shift Z**. One drag or grouped operation is a single history step. History holds 64 steps. |

## Timeline

Each layer has a position track over three seconds at 10 ms resolution. Click the ruler to scrub, or use Home and End. The track shows the primary layer. **K** toggles position keys at the current time across the selection. Click a diamond to select it, then drag horizontally to retime that key. Dropping on an occupied time keeps the existing key. Use **[** and **]** or the transport arrows to step to adjacent keys. Press Space to play. The speed button cycles between 1×, 2× and 0.5× during preview. Export always uses the three-second linear loop.

## Live source editing

![Canto Studio split CSS editor and native artboard preview](studio-source.png)

Choose **Source** or press **E**. Switch between the **view.ui** and **style.css** tabs, edit the code and watch the native preview. For example, change the sun's `50%` key to `transform: translate(0px, -62px);` and click Play. Invalid edits display a message and leave the last valid preview visible. **Apply** or **Cmd/Ctrl Enter** commits a valid draft as one undo step. **Cancel** or **Escape** discards it. Editing never writes back to the original files. Use Export to save a new bundle.

## Open and export

Open a trusted `.canto`, `.ui` or `.css` document with **Open** or drop it onto the window. Export current work first because opening replaces the document. The importer first looks for a sibling with the same stem, then falls back to `view.ui` or `style.css`.

Studio edits a **flat scene subset**. The full runtime accepts more CSS than the visual editor. Unsupported rules, properties, nested views, duplicate declarations and missing bindings are rejected. The editor emits canonical formatting and generated animation names. Use the original files for comments and authoring metadata.

- A plain `Window` contains `Box`, `Text` and `Image` children with unique simple IDs. The optional `data-name` stores the layer name. Every child has a corresponding ID rule. The root uses relative positioning, hidden overflow and a background.
- Each child needs absolute positioning and explicit left, top, width and height. Use px or percentages. Percentages remain relative on the compact artboard. Layers support opacity, a uniform pixel radius, clip-path and `display: none` for hidden layers.
- A box supports a solid or gradient background. Text uses trimmed literal content, color, pixel font size, numeric font weight, and serif or sans-serif. An image uses `src="asset0"` through `asset127` and `object-fit: cover`. Keep the numbered files contiguous beside the source.
- Position animation uses one named `3s linear infinite` track per animated layer. Stops contain `transform: translate(x, y)` with pixel offsets from the base position. Bindings, arbitrary style cascades, shared tracks and nested component editing remain outside this subset.

Click **Export** and choose a parent folder. Studio creates a new Postcard folder with a numeric suffix if necessary.

| File | Use |
| --- | --- |
| `scene.canto` | Editable JSON model, including hidden layers and animation keys |
| `view.ui` and `style.css` | Flat Canto view for runtime use and reimport |
| `Postcard.ui` and `Postcard.css` | Compiled component fragment with a slot |
| `assetN.png` or `assetN.svg` | Register bytes with your canvas as `assetN` before drawing |

## Edit the Vector HUD

Open the [Vector race display](../studio/scenes/Vector.ui) with its [paired stylesheet](../studio/scenes/Vector.css). The scene contains 28 editable layers, including an animated interceptor, course marker and boost meter. In the layer list choose Interceptor, press **]** to visit its middle key, then reposition the hull. Shift-select the cockpit, exhaust, haze and stripe to move all parts together. The values on the HUD are design content.

```sh
cargo run --features desktop --bin canto-studio -- --open studio/scenes/Vector.ui
cargo run --features desktop --bin canto-studio -- --open studio/scenes/Vector.css --snapshot target/vector.png
cargo run --features desktop --bin canto-studio -- --source --snapshot target/source.png
cargo run --features desktop --bin canto-studio -- --export target/new-postcard
cargo run --features desktop --bin canto-studio -- --open target/new-postcard/view.ui --export target/reopened
```

Export folders must be new. Snapshot mode captures the editor at 1280 × 824. Opening a file on the command line uses the same importer as the window.
