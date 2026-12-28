#!/bin/sh
set -eu
cd "$(dirname "$0")/../.."
export CARGO_TARGET_DIR="$PWD/target"
cargo build --locked --bin canto
work="$PWD/target/authoring"
mkdir -p "$work"
cp comparisons/authoring/package*.json "$work/"
npm ci --prefix "$work" --ignore-scripts --no-audit --no-fund
NODE_PATH="$work/node_modules" node comparisons/authoring/react.cjs
QT_QPA_PLATFORM=offscreen QT_QUICK_CONTROLS_STYLE=Basic QML_DISABLE_DISK_CACHE=1 \
UV_CACHE_DIR="$PWD/target/qt-cache" UV_PYTHON_INSTALL_DIR="$PWD/target/qt-python" \
uv run --no-project --python 3.12 --with PySide6-Essentials==6.12.1 python comparisons/authoring/qt.py
uv run --no-project --with tiktoken==0.12.0 comparisons/authoring/count.py > "$work/cost.csv"
cat "$work/cost.csv"
