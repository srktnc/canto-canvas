#!/bin/sh
# Stage and verify source distributions without uploading to a registry.
set -eu
cd "$(dirname "$0")/.."
test -z "$(git status --porcelain)" || { echo "Commit or isolate pending changes first" >&2; exit 1; }
export CARGO_TARGET_DIR="$PWD/target/release-check/$(git rev-parse HEAD)"
cargo package --workspace --exclude canto-cli --exclude canto-studio --exclude canto-mcp --exclude canto-3d --all-features --locked
python3 tools/audit-release.py
