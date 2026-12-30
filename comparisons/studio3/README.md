# Studio and MCP authoring probes

Run `cargo test --locked -p canto-studio -p canto-mcp --features desktop probe_ -- --nocapture --test-threads=1`.
Each [row](cpu.csv) is one operation, measured on an Apple M4 Max in the debug profile
with four warmups and 31 samples. Independent builds may share the machine.
The 160 × 90 comparison operates on decoded image data. Its separate integration
test checks the full GPU capture and transactional rejection path.
