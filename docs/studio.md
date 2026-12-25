# Canto Studio

![Canto Studio editing the animated sun on a postcard](studio.png)

Run `cargo run --release --features desktop --bin canto-studio`. The editor starts with a layered postcard. Its canvas displays the XML and CSS that the editor will export.

## Edit a scene

1. Choose a layer from the left panel. Drag it across the artboard or drag its bottom-right corner to resize. For overlapping polygons, use the layer list to select the intended object. Picking uses rectangular bounds.
2. Drag a numeric field horizontally to adjust position, size, corner radius, font size or opacity. Click a swatch to set a solid fill. A text layer has an editable text field. Use **+ Text**, **+ Shape** or **Import PNG / SVG** to create layers. Dragging an external image into the window also imports it.
3. Use Forward and Backward to change stacking. The eye toggles visibility. Duplicate, delete, undo and redo operate on the project. The undo history retains up to 64 changes.
4. Click the timeline and add a position keyframe. On a layer with keyframes, moving the object records its position at the current time. Click an existing key and remove it to clear that position. Press Space to play the three-second loop.
5. Choose **480 px** to preview the compact layout. Return to **640 px** for direct manipulation. Press P or Preview to hide the editing tools, then Escape to return.

## Export and reopen

Click Export and choose a parent directory. Canto creates a fresh Postcard directory with a numeric suffix if necessary. Reopen `scene.canto` using Open or by dropping it into the window. Import and export your own trusted projects. Opening replaces the current document, so export unsaved work first.

| File | Use |
| --- | --- |
| `scene.canto` | Editable layer model, including hidden layers and animation keys |
| `view.ui` and `style.css` | Standalone Canto view for `Ui::parse` |
| `Postcard.ui` and `Postcard.css` | Reusable fragment with a slot. Include it in a compiled parent and load the accompanying stylesheet |
| `assetN.png` or `assetN.svg` | Register the bytes on your canvas under `assetN` before drawing |

For automation, pass `--snapshot target/editor.png` or `--export target/new-postcard` to the executable. These commands operate on the built-in document. The export directory must not exist.

This release edits a flat layer list with up to 128 layers. It opens its own project format. General CSS round-tripping, freeform editing of path points, nested component authoring and arbitrary timeline lengths remain outside the editor.
