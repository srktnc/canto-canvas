# Phase 87 sparse style updates

Build the release example style_sweep on 2bf48df and the current commit. Run the two binaries in alternating order for six rounds. Each scenario updates 1,000-node XML with one or two edits, discards 20 warmups and measures 120 mutations through try_layout. No drawing or GPU wait. Apple M4 Max. See [paired.csv](paired.csv).

| Edit | Before median p50 µs | After median p50 µs |
| --- | ---: | ---: |
| Single class | 49.54 | 49.19 |
| Adjacent classes | 50.17 | 50.17 |
| Distant classes | 684.90 | 49.94 |
| Single inline | 50.27 | 49.69 |
| Adjacent inline | 51.21 | 51.04 |
| Distant inline | 670.92 | 50.94 |

Distant paint edits now resolve two styles instead of 1,000. Neither version performed layout passes in these cases. Nonlocal rules still require rematching the view. Responsive or parent-dependent changes can require full resolution. This is a CPU benchmark of style invalidation, not frame rate.

## Repeated siblings

[Memory and setup benchmarks](../render/README.md#memory-and-setup-costs-for-repeated-siblings) cover sharing resolved styles for nearby siblings with identical matched rule lists in one cascade pass. This applies to XML and compiled views. Inline declarations, nonempty text and tolerant parsing bypass the lookup. The styles_resolved counter continues to count elements participating in resolution, including a reused result.
