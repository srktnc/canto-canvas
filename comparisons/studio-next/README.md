# Studio authoring probes

From the workspace root run `cargo test --locked -p canto-studio --features desktop --bin canto-studio probe_ -- --nocapture --test-threads=1`. Each probe verifies behavior, then times 31 CPU samples after four warmups in the unoptimized development profile. Results use Apple silicon with concurrent build activity, so compare only identical operations under controlled conditions. No GPU, file I/O or window presentation is timed. Each row records a different operation, not a speedup over a previous row.
