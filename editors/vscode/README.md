# Canto Canvas for VS Code

This local extension forwards full-buffer edits to the `canto lsp` stdio server and highlights tags, bindings and embedded CSS in `.ui` documents. Completion works for tags, attributes and common Canto properties in `style.css` or `*.canto.css`.

Install the CLI and dependencies from the repository root.

```sh
cargo install --path . --bin canto --locked
npm ci --prefix editors/vscode --ignore-scripts
code --extensionDevelopmentPath="$PWD/editors/vscode" /path/to/counter
```

A trusted VS Code workspace is required. If VS Code cannot find the CLI on PATH, set the user setting `canto.executable` to the absolute executable path. To keep using another editor for Qt Designer files, associate those paths with XML or Qt in VS Code's file associations.

The server validates XML and bindings in standalone buffers. It does not read files referenced by Includes. Run `canto check` in the project directory to follow imports and validate selectors against the actual tree. Property completion is a curated list, while CSS parsing follows the linked engine. There is no semantic rename, code formatting or go-to-definition support.
