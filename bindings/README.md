# Canto bridge v1 preview

Build with `cargo build --locked --manifest-path bindings/Cargo.toml`. This standalone workspace produces a shared library and an executable. The bridge is for trusted application data.

[C](canto.h), [C++](canto.hpp), [C#](dotnet/Canto.cs), [Python](canto.py) and [LuaJIT](canto.lua) call the shared library. Set CANTO_LIBRARY to its absolute path for Python and LuaJIT. Put the library beside your .NET assembly. [Node.js](canto.mjs) passes the same JSON to the CLI over stdin. Set CANTO_BRIDGE to the executable path.

Send one UTF-8 [request](sample.json) with inline XML, optional CSS, integer width and height, optional click coordinates, optional elapsed_ms and optional png. Coordinates use a scale of one. Each call creates a new view. A response contains layout bounds, the click or slider action, and an optional base64 PNG. An error response contains an error string. A C caller owns each non-null reply and must call canto_free_v1 once. No native window, live session or script execution is provided.

The PNG path uses the CPU subset described in [the engine guide](../docs/engine.md). Only the PNG samples motion at elapsed_ms. Hit testing uses the initial layout. Maximum input size is 1 MiB, maximum axis length 8192, maximum area 16,777,216 pixels.

Run `sh bindings/check.sh` on macOS or Linux with a C++17 compiler, Python 3 and Node.js. The script also checks LuaJIT and the .NET 10 SDK when installed. It compares layout, input and PNG results across languages.
