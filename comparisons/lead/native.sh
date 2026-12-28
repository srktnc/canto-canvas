#!/bin/sh
# Run after building both binaries per README. No overlapping timed tasks.
set -eu
cd "$(dirname "$0")/../.."
export UV_CACHE_DIR="$PWD/target/qt-cache" UV_PYTHON_INSTALL_DIR="$PWD/target/qt-python" QML_DISABLE_DISK_CACHE=1
out=comparisons/lead
for round in 1 2 3;do
  case "$round" in
    1) order="gpui ra qt";;
    2) order="ra qt gpui";;
    3) order="qt gpui ra";;
  esac
  for engine in $order;do
    case "$engine" in
      gpui) target/release/canto-gpui-bench >"$out/gpui-$round.csv";;
      ra) target/sprint/ra-tiles >"$out/ra-$round.csv";;
      qt) uv run --no-project --python 3.12 --with PySide6-Essentials==6.12.1 python comparisons/qt/bench.py >"$out/qt-$round.csv";;
    esac
    if [ "$engine" != qt ];then python3 comparisons/lead/endpoints.py "$engine";fi
  done
done
