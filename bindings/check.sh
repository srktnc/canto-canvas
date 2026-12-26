#!/bin/sh
set -eu
cd "$(dirname "$0")"
export CARGO_TARGET_DIR="${CARGO_TARGET_DIR:-$PWD/target}"
cargo build --locked
dir="$CARGO_TARGET_DIR/debug"
case "$(uname -s)" in
  Darwin) ext=dylib; export DYLD_LIBRARY_PATH="$dir" ;;
  Linux) ext=so; export LD_LIBRARY_PATH="$dir" ;;
  *) echo "Requires a Unix shell and compiler"; exit 1 ;;
esac
export CANTO_LIBRARY="$dir/libcanto_bridge.$ext" CANTO_BRIDGE="$dir/canto-bridge"
out="$(mktemp -d)"
trap 'rm -rf "$out"' EXIT
c++ -std=c++17 smoke.cpp -L"$dir" -lcanto_bridge -Wl,-rpath,"$dir" -o "$out/cpp"
"$out/cpp" <sample.json >"$out/cpp.json"
python3 -c 'import canto,json,sys; print(json.dumps(canto.request(json.load(sys.stdin))))' <sample.json >"$out/py.json"
node --input-type=module -e 'import {request} from "./canto.mjs"; import fs from "node:fs";console.log(JSON.stringify(request(JSON.parse(fs.readFileSync(0,"utf8")))))' <sample.json >"$out/js.json"
if command -v luajit >/dev/null; then
    luajit -e 'print(require("canto")(io.read("*a")))' <sample.json >"$out/lua.json"
fi
if command -v dotnet >/dev/null; then
    dotnet build dotnet/Smoke.csproj -o "$out/net" --nologo
    cp "$CANTO_LIBRARY" "$out/net/"
    dotnet "$out/net/Smoke.dll" <sample.json >"$out/net.json"
fi
python3 - "$out" <<'PY'
import base64, json, pathlib, sys
files = sorted(pathlib.Path(sys.argv[1]).glob("*.json"))
values = [json.loads(p.read_text()) for p in files]
assert all(x == values[0] for x in values)
assert values[0]["action"] == {"click": "start"}
assert base64.b64decode(values[0]["png"]).startswith(b"\x89PNG")
print("Matching layout, action and PNG in", ", ".join(f.stem for f in files))
PY
