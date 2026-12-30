# Professional application workload samples

Run `cargo run --locked -p canto-canvas --example control_tasks --features shadcn` on an Apple silicon Mac to reproduce the [CPU operations](measurements.csv). Each row records the newly added operation for that revision in an unoptimized development build, with 20 warmups and 200 timed iterations. Durations are nanoseconds. The host also ran separate builds. Operations differ across rows and the numbers do not measure improvements over older revisions.

The mixed workload keeps a 50,000-node graph, a 10,000-row grid and a 10,000-item tree resident. Each iteration selects an item, edits the table, transfers tabs, serializes and restores a workspace, undoes a window merge and checks a node pick. This probes the models. Native drag and drop, OS-level shortcuts and GPU presentation are outside the timer.
