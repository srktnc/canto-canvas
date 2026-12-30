# Canto Canvas for VS Code

This local extension forwards full-buffer edits to the `canto lsp` stdio server and highlights tags, bindings and embedded CSS in `.ui` documents. Completion works for tags, attributes and common Canto properties in `style.css` or `*.canto.css`.

Install the CLI and dependencies from the repository root.

```sh
cargo install --path tools/canto-cli --locked
npm ci --prefix editors/vscode --ignore-scripts
code --extensionDevelopmentPath="$PWD/editors/vscode" /path/to/counter
```

A trusted VS Code workspace is required. If VS Code cannot find the CLI on PATH, set the user setting `canto.executable` to the absolute executable path. To keep using another editor for Qt Designer files, associate those paths with XML or Qt in VS Code's file associations.

The server validates XML and bindings in standalone buffers. It does not read files referenced by Includes. Run `canto check` in the project directory to follow imports and validate selectors against the actual tree. Property completion is a curated list, while CSS parsing follows the linked engine. Local prop bindings support hover and go-to-definition in complete XML. Completion includes inline Style properties. See the ID navigation scope below. Formatting is not implemented.

## Build a local VSIX

From a source checkout, run `sh editors/package.sh` with Node.js 22 or later and npm. The script checks the grammar, installs locked runtime dependencies into a temporary staging directory and runs [VS Code's packaging tool](https://code.visualstudio.com/api/working-with-extensions/publishing-extension). It leaves both editor artifacts under `target/editor-build`. Use **Extensions → Install from VSIX** with `canto-canvas.vsix` and then open a trusted Canto project. The local publisher ID is `canto-local`. Marketplace publication is a separate maintainer action.

## JetBrains syntax highlighting

The [JetBrains TextMate importer](https://www.jetbrains.com/help/idea/textmate.html) accepts a VS Code grammar directory. Enable the bundled **TextMate Bundles** plugin, open **Settings → Editor → TextMate Bundles**, choose **Add** and select `target/editor-build/canto-textmate`. You can also select the source directory `editors/vscode` directly. The importer uses the grammar only.

Open a `.ui` file containing `<Text>{gain}</Text>` and a `<Style>` block to check XML, binding and embedded CSS highlighting. Check for conflicting file associations if your IDE already assigns `.ui` to a different language. Run `canto check` for project diagnostics.

## Preview and inspect in VS Code or Cursor

Install the local VSIX in a compatible extension host, put the matching Canto CLI on PATH and open a trusted workspace. With a saved local `.ui` active, run **Canto: Preview Current Component** or **Canto: Inspect Layout JSON** from the command palette. For `panel.ui`, the extension uses `panel.css` if present, otherwise `style.css`, and passes `panel.props.json` if present. Save all inputs before invoking the command. The preview uses an image-only webview without scripts. It requires GPU access for the CLI. No application binary is built.

ID navigation and rename are scoped to **open** sibling templates and stylesheets
in the same directory. Use Go to Definition on a CSS `#id` or Find All References
on the matching XML `id`. Rename skips ambiguous IDs, color literals, comments and
strings. Only simple static IDs in standalone stylesheets are edited. Inspect the
edits before accepting them, especially for runtime ID strings in Rust. CSS spelling
suggestions use UTF-16 positions and require no filesystem reads.

## Native extension tests

Build with `cargo build --locked -p canto-cli` and run
`python3 editors/test-host.py '/Applications/Visual Studio Code.app/Contents/MacOS/Code' target/debug/canto`.
The first argument may also point to the Cursor desktop executable. Each run uses
temporary profile, extension and project directories. It starts the actual LSP
server and verifies CSS definitions, inspected bounds and the GPU preview tab.
The test profile trusts only its generated fixture and is removed on exit. The
local Code 1.151.1 check passed on macOS. Cursor still needs a native run.
