#!/bin/sh
# Build a local VSIX with locked runtime dependencies and a grammar-only
# directory for the JetBrains TextMate Bundles plugin.
set -eu
cd "$(dirname "$0")/.."
out="$PWD/target/editor-build"
mkdir -p "$out"
stage=$(mktemp -d "$out/stage-XXXXXXXX")
trap 'rm -r "$stage"' EXIT
node editors/check.mjs
node --check editors/vscode/extension.js
cp editors/vscode/package*.json editors/vscode/extension.js editors/vscode/README.md editors/vscode/canto.tmLanguage.json "$stage/"
cat LICENSE-MIT LICENSE-APACHE > "$stage/LICENSE.txt"
printf '%s\n' '**/*.ts' '**/*.map' > "$stage/.vscodeignore"
bundle="$out/canto-textmate"
mkdir -p "$bundle"
cp "$stage/canto.tmLanguage.json" "$stage/LICENSE.txt" "$bundle/"
node - "$bundle/package.json" <<'JS'
const { name, displayName, license, version, contributes } = require('./editors/vscode/package.json');
const { languages, grammars } = contributes;
require('node:fs').writeFileSync(process.argv[2], JSON.stringify({
    name, displayName, license, version, contributes: { languages, grammars }
}, null, 2));
JS
export npm_config_cache="$out/npm" npm_config_ignore_scripts=true
cd "$stage"
npm ci --omit=dev --no-audit --no-fund
npm exec --yes --package=@vscode/vsce@4.1.1 -- vsce package --out "$out/canto-canvas.vsix"
