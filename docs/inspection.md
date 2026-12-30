# Inspector and local model tools

Turn on performance mode in Studio and export a trace. A frame records the
latest observed uncached layout cause (text, style, viewport or full build).
A null reason means no new layout was observed. The last pass and leaf counts
can persist across cached frames. Paint activity highlights the first matching
counter in the order upload, animation, transform and retained instances. A
vector-only frame can have no box activity. Host and GPU instance buffers are
separate from upload traffic. They exclude textures and other allocations.

Studio records time blocked on a GPU fence separately from total frame wall time.
Hosts that collect timestamp queries can attach a pass with
`Inspector::gpu_pass(start, end, queue.get_timestamp_period())` on the same frame.
Missing or reversed timestamps are left unavailable. To inspect redundant
updates, call `Inspector::dependency_graph(&signal)` before and after a model
change. Follow readers from index zero, checking execution counts on effects and
memos. Indices are local to a snapshot. The graph includes live subscriptions
only and contains no model values.

## Read-only project snapshot

By default `canto-mcp` accepts inline views only. To expose a trusted component,
list its entry, stylesheet, then each permitted included file in the server
launch configuration.

```sh
canto-mcp --project panel.ui style.css widgets/value.ui widgets/button.ui
```

All files must be under the entry directory after canonicalization. Startup
reads at most 256 KiB total and at most 62 additional UI files. Includes resolve
against the supplied snapshot with relative paths and no parent segments.
Restart to refresh. No client tool can add a file or change the chosen root.

Call `canto_validate_project` with an optional props object and viewport width
and height. It returns the schema and validated node count without replacing
the active view. A missing include fails at startup. Loop cardinalities are
checked against a conservative 1,024-node budget before rendering.
