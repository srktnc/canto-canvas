# Canto bridge

Build with `cargo build --locked --manifest-path bindings/Cargo.toml`. This standalone workspace produces a shared library and an executable. The bridge is for trusted application data.

[C](canto.h), [C++](canto.hpp), [C#](dotnet/Canto.cs), [Python](canto.py) and [LuaJIT](canto.lua) call the shared library. Set CANTO_LIBRARY to its absolute path for Python and LuaJIT. Put the library beside your .NET assembly. [Node.js](canto.mjs) passes the same JSON to the CLI over stdin. Set CANTO_BRIDGE to the executable path.

Send one UTF-8 [request](sample.json) with inline XML, optional CSS, integer width and height, optional click coordinates, optional elapsed_ms and optional png. Coordinates use a scale of one. Each v1 call creates a new view. A response contains layout bounds, the click or slider action, and an optional base64 PNG. An error response contains an error string. A C caller owns each non-null reply and must call canto_free_v1 once. The v1 endpoint is stateless and has no native window or script execution.

The PNG path uses the CPU subset described in [the engine guide](../docs/engine.md). Only the PNG samples motion at elapsed_ms. Hit testing uses the initial layout. Maximum input size is 1 MiB, maximum axis length 8192, maximum area 16,777,216 pixels.

Run `sh bindings/check.sh` on macOS or Linux with a C++17 compiler, Python 3 and Node.js. The script also checks LuaJIT and the .NET 10 SDK when installed. It compares layout, input and PNG results across languages.

## Retained sessions (v2)

A session retains a component program, current properties, control values, focus and layout across calls. The v1 request API remains available. These calls use local JSON, no native window, filesystem includes or model service.

- C: `canto_open_v2` returns a nonzero handle. Send a UTF-8 byte pointer and length with `canto_send_v2`. Free each reply once with canto_free_v1. Close with canto_close_v2. Calls are synchronous on the creating thread. Invalid handles, invalid UTF-8 and requests over 1 MiB return NULL. Application errors are JSON replies with an error field.
- C++: construct `canto::Session` and call send. Destroy on the same thread.
- Python: use `with canto.Session() as view:` and `view.send(command)`. C#: use `using var view = new Canto.Session();` and `view.Send(json)`. Avoid switching threads across awaits.
- Node.js: `session(commands)` runs one array in a single bridge process. To stream requests use `canto-bridge --session` with one JSON command per line. For LuaJIT, create a session with `local s=require("canto_session")()`. Call `s:send(json)` and `s:close()`. The original canto.lua wrapper retains v1.

[Example session](session.jsonl) uses mount, drive, resize and inspect. Use `{"op":"set","props":{"active":false}}` for a full typed data replacement. The original session survives failed mount and set operations. Drive applies successful steps up to the first failed assertion. The response includes nodes, size, props, focus and action report. Run `sh bindings/session-check.sh` to check the same sequence from C, C++, Python, Node and optionally LuaJIT and .NET.
