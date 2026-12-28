#!/bin/sh
set -eu
cd "$(dirname "$0")"
export CARGO_TARGET_DIR="${CARGO_TARGET_DIR:-$PWD/target}"
cargo build --locked
dir="$CARGO_TARGET_DIR/debug"
case "$(uname -s)" in
 Darwin) ext=dylib;;
 Linux) ext=so;;
 *) echo "use macOS or Linux"; exit 1;;
esac
export CANTO_LIBRARY="$dir/libcanto_bridge.$ext" CANTO_BRIDGE="$dir/canto-bridge"
out="$(mktemp -d)"
trap 'rm -r "$out"' EXIT
cc -std=c11 session.c -L"$dir" -lcanto_bridge -Wl,-rpath,"$dir" -o "$out/c"
c++ -std=c++17 session.cpp -L"$dir" -lcanto_bridge -Wl,-rpath,"$dir" -o "$out/cpp"
for lang in c cpp; do "$out/$lang" <session.jsonl >"$out/$lang.jsonl"; done
python3 -c 'import canto,json,sys
with canto.Session() as s:
    for line in sys.stdin: print(json.dumps(s.send(json.loads(line))))' <session.jsonl >"$out/python.jsonl"
node --input-type=module -e 'import {session} from "./canto.mjs";import fs from "node:fs";for(const row of session(fs.readFileSync(0,"utf8").trim().split("\n").map(JSON.parse)))console.log(JSON.stringify(row))' <session.jsonl >"$out/node.jsonl"
if command -v luajit >/dev/null;then
 luajit -e 'local s=require("canto_session")();for line in io.lines() do print(s:send(line)) end;s:close()' <session.jsonl >"$out/luajit.jsonl"
fi
if command -v dotnet >/dev/null;then
 dotnet build dotnet/Smoke.csproj -o "$out/net" --nologo
 cp "$CANTO_LIBRARY" "$out/net/"
 dotnet "$out/net/Smoke.dll" --session <session.jsonl >"$out/csharp.jsonl"
fi
python3 - "$out" <<'PY'
import pathlib,json,sys
files=sorted(pathlib.Path(sys.argv[1]).glob("*.jsonl"))
values=[[json.loads(s) for s in p.read_text().splitlines()] for p in files]
assert all(x==values[0] for x in values)
initial, click, resize, final=values[0]
assert initial["props"]["active"] is False
assert click["events"]["actions"][0]["event"]=="Changed"
assert resize==final and final["size"]==[420,240]
assert final["nodes"][1]["text"]=="Güç true" and final["focus"]=="toggle"
print("Matching sessions:", ", ".join(f.stem for f in files))
PY
