# Renderer and text probes, phases 307–326

All numbers come from a local Apple M4 Max. Builds and tests shared the machine
during development. Compare release builds of the same workload under controlled
conditions. The numbered files record the code at each phase. The final examples
include all later changes. Phase 307 adds a manual CI job for a release smoke
test. Existing PR checks remain unchanged.

Run `python3 comparisons/render3/measure.py PHASE EXAMPLE --out target/probes`.
Use a fresh output directory and add `--release` to use the optimized profile.
Phases other than 316 and 326 used the development profile. Row and column
labels identify units. Timings include GPU completion only in fenced probes.

| Phase | Example | Measured operation and limits |
| --- | --- | --- |
| 307 | render_sweep | Six offscreen CPU, GPU wait and transfer scenarios. |
| 308 | profile | Submit, completion wait and optional raw query pairs. A blank GPU value means the device gave no valid positive interval. Completion wait does not isolate GPU execution. |
| 309 | frame_mailbox | Coalescing and worker reply on CPU. Use LatestFrame::replace and poll for snapshots that are safe to skip. Ordered input events belong outside this mailbox. |
| 310 | parallel_documents | Eight independent 257-node documents, prepared on at most four workers. One tree stays serial. |
| 311 | indirect_tiles | 10,000 resident, opaque solid rectangles drawn through one indirect call. |
| 312 | indirect_tiles | Precompact indices once on GPU for an immutable viewport. Ten warmups exclude compaction. The readback test checks overlap and the final partial group. |
| 313–314 | render_sweep | General regression sample for adjustable idle texture and buffer budgets and a three-format pipeline cache. The workload does not isolate pressure or format switches. |
| 315 | present_probe | Synthetic input to presentation return with a 120 Hz target. It does not measure physical input to scanout. |
| 316 | run.py | One release pass over existing native comparisons. Only compare Flutter with canto-readback. |
| 317–319 | text_pipeline | Rustybuzz single-direction shaping, outline coverage, fallback and a per-face bounded MRU. |
| 320 | glyph_batch | 180 prebuilt label runs in one instanced GPU draw. |
| 321–322 | text_pipeline | Three-channel distance prototype on a single A and variable weight shaping. |
| 323 | font_fallback | Check logical offsets and count missing glyphs with installed fonts. Pass font paths explicitly outside macOS. This checks shaping, not color emoji rasterization. |
| 324 | fragment_read | Copy 31 rows from a 100,000-line document without reading a complete snapshot. |
| 325 | text_pipeline | Transient rich composition, cursor range checks and selection replacement. |
| 326 | glyph_batch | Alternate the display list and R8 paths in each process. Ten warmups, 100 measured samples per path. |

## Integration

Use `canto_canvas::render::indirect::IndirectTiles` with an RGBA8 target and
a device supporting storage buffers, indirect commands and compute. Bounds
are expressed in NDC, colors are premultiplied. Call cull once before the
first draw to compact offscreen tiles. This bounded experimental path uses
one cooperative compute group to preserve draw order. It does not replace
the default rounded-box path. See [the example](../../examples/indirect_tiles.rs).

For an application-owned font, use `canto_canvas::text::OutlineFace` with
a configured axis before creating a ShapeCache. shape_paragraph returns
directional fallback runs. Missing characters use the primary face's missing
glyph marker. The coverage backend consumes a single face, size and viewport
per batch. The fixed R8 page is 1024 × 1024. It draws monochrome outlines
only. Color emoji, arbitrary transforms and dynamic mixed styles stay on
the normal paint path. DistanceField approximates curves with fixed
subdivision and simple cyclic edge colors. It is an offline prototype with
no production shader or corner correction.

The first [release run](326.csv) overlapped build activity. In three
[repeat runs](recheck.csv), the median of per-run fenced p50s was 422.125 µs
for the display list and 186.167 µs for the instanced coverage example.
The workload uses the same text, font and tile count. Layout, baseline,
hinting and rendering methods differ. No byte-equivalence or general
application speedup is implied. The new path is opt-in.

## Reproducing the framework comparison

Build the current Canto and egui release comparator with the instructions in
[egui](../egui/README.md). Supply the local binaries and SDK caches described
in [the existing comparison](../lead/README.md), then run
`python3 comparisons/render3/run.py`. The local run rebuilt Canto and egui
and reused existing GPUI, Slint and Flutter release binaries. Qt runs via
PySide6. No external framework source was imported into the library.
