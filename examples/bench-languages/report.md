# Benchmarks of languages on Inuit’s work

**{mode}: {rounds} rounds at {percent}% of the full workload.** Machine load: `{load}`.
Every comparison with Rust gave **zero differences**. Each cell shows the
median elapsed time, its ratio to Rust’s median for that workload and the
[minimum–maximum] in milliseconds. A ratio below 1 means less time.

| Work | Rust | Zig | Inauguration |
| --- | ---: | ---: | ---: |
{table}

## What ran and what matched

- **Points.** `inuit-soft` computes distance and coverage for up to ten million
  points near or inside 1,024 rounded rectangles. The check compares the
  32 bits of each distance and the integer coverage together. Rust uses
  `libm::sqrtf` and Zig uses `@sqrt`. Inauguration calls the renderer’s
  distance and coverage functions in `inaug/scene/edge.in`. The timer
  includes unpacking each shape into eight stack words, once per point
  in this batch and once per rectangle when painting. Straight sides
  skip the square root where that preserves the `f32` result.
- **Glyph masks.** Each set converts eight Geist Regular outlines to 2,949
  coverage bytes: A and s at 40 px, i at 24 px, o at 28 px and t, e, g and ?
  at 34 px. Those atlas slots supply 36 of the 236 glyph draws. This is a
  count of uses, not the fraction of frame time spent generating masks.
  Rust flattens the font outlines once. Zig and high-level Inauguration get
  copies of the same device-space segments and bounds. Like Rust’s production
  rasterizer, both sort crossings, apply nonzero winding and average horizontal
  overlap on four scans per row. The ports support at most 64 columns, 32
  active edges per row and 16 crossings per scan. Inauguration builds a
  first-row index inside each timed call for up to 255 segments and 64 rows.
  It merges new edges with survivors in input order so equal crossings stay
  stable. Above either threshold it scans all segments per row. Both paths
  use the same 1,024-byte workspace. A capacity error returns zero and the
  caller must discard any rows already written. The driver checks each
  painter against the frozen atlas before timing and every output byte after
  each batch. The timer excludes font setup, flattening, input packing, atlas
  placement, painting and comparison. Every repetition has its own output.
- **Damage discovery.** Each scan compares consecutive record streams in the
  tint, shift, clip and restore cycle and unions clipped old and new bounds.
  All three scans are benchmark implementations for this fixed screen with
  finite rectangle and glyph records, canonical zeros and immutable masks.
  Rust compares record fields; the ports compare bytes. Outside timing,
  `repaint_region_with_scratch` supplies the expected region for each step
  and its pixels must match fresh paint. We also check an unchanged frame.
  The timer includes writing one region per transition. It excludes input
  validation, comparison with the oracle, clip preparation and painting.
  The scans do not handle effects, groups, transformed content or images.
- **Painting.** All three CPU painters replay the six rectangles alone, then
  all {records} records in drawing order with a 256 × 256 byte mask atlas
  (pages: {pages}). Each pass starts with the opaque background. The check compares
  all 780 × 1688 pixels after each batch. Glyphs change {ink} pixels.
  The records and masks come from `CompanionScreen.inui`, `context.json`
  and Geist Regular at scale 2. No font work runs inside the paint timer.
  Inauguration copies opaque spans from earlier rows of the same rectangle.
  At rounded corners it extends a span toward the inner arc only where the
  exact coverage of the new endpoint after clipping is 255.
  On one side of the rectangle’s centre, distance varies monotonically.
  If both ends of a 32-pixel block have the same distance, Inauguration
  computes coverage once and still blends each covered pixel separately.
- **Changed companion (full repaint and retained damage).** Each cycle tints the first panel,
  moves the last label 17 pixels right, clips the third panel at x = 530,
  then restores the original. Each edit starts from the original records.
  The retained destination starts with the original picture and carries each
  result forward. Production Rust repaint gives the damage from the preceding
  state, including the ink that must disappear. All three painters replay the
  same rectangles and fixed atlas glyphs with record clips intersected with
  that damage. The opaque background replaces every pixel inside it.
  Before timing, the driver checks all four pictures against full Rust paints,
  verifies the footprint on zeroed pixels and checks how many pixels a
  deliberately short tint misses. It compares every pixel after each draw.
  The timer covers drawing only. Damage discovery, clip preparation, clearing
  the full destination, comparison and presentation are outside it. Pixel
  counts describe target area, not overdraw or mask generation.
  The checker saves only the affected rows and uses the original picture
  elsewhere. The driver reports record, mask, picture and saved row bytes.
- **Data.** Each call parses the companion JSON, looks up four headings,
  the five `choose:` actions, labels and tags, then the log caption and text.
  The check compares 300 bytes per call. Rust and Inauguration each call
  `inuit-core`’s JSON parser inside the timer with a fresh 4 KiB arena.
  `data.in` selects fields, traverses arrays and assembles actions through
  bindings for JSON access, number formatting and bounded output. Zig reads
  compact unescaped strings and copies decimal digits directly. This compares
  whole binding workloads, not three independent parsers or View IR parsing.
- **Editing.** Replace the selection `文` in `A文Z` with `é界`, move left
  twice and right once, then delete backward and forward. The check compares
  all three UTF-8 text snapshots and six caret byte offsets per trace against
  `inuit-core::edit`. Inauguration calls the scalar editor in `inaug/input/edit.in`
  with the engine’s UTF-8 bindings. Zig steps over UTF-8 continuation bytes
  directly. Both adapters assume valid input and these field lengths.
- **Springs.** `inuit-anim` samples 1,000 retargeted springs with critical,
  under- and overdamping at up to 100,000 increasing times up to one second.
  A separate pass compares both 64-bit words of every position and velocity
  pair in chunks of 250 moments. The timer excludes setup and comparison.
  Inauguration’s `Float` is 64-bit. The port passes pointers rather than
  floats through C and converts counts using the binary64 representation.
  All inputs are finite and in flight.
- **Wrapped screens.** A column stacks `Read the trail guide` and `Save the
  route marker` with a 5 px gap. Each language supplies the cached reflow
  below through `TextMeasurer`. All three time the same Rust `inuit_layout::layout`,
  including measurement, glyph conversion, sibling placement and frame writes.
  The standalone and wrapped rows call the same unmodified reflow kernels.
  Binding, shaping, packing and reference layout happen before timing.
  Each label contributes its exact advance sum and three adjacent `f32`
  widths centred on that sum minus 0.01 px. The lower neighbour must wrap,
  and wrapping the first label must move the second. At 88 and 61 px both
  labels wrap. Fresh `inuit_text::layout` supplies the reference measurements
  printed for each width. These are fresh layouts, not incremental updates.
  Every frame checks four rectangles, both text origins, line counts, widths,
  minimum widths, heights and 35 glyph IDs, x positions and baselines by bits.
  This excludes editing cells, contextual reshaping in the kernels and paint.
- **Cached text reflow.** Geist Regular at 18 px shapes two companion labels
  and `13458 76029` for timing. All three benchmark kernels choose breaks
  and place glyphs from the same unwrapped IDs, space flags and advances.
  They time exact fit, 0.005 and 0.02 px below exact for all three runs,
  plus 88 and 61 px for the two labels. The first two widths fit within
  the engine’s 0.01 px allowance. Digit widths of 24 and 8 px force breaks
  within words, so they are checked only. Untimed checks also cover the
  original `12345 67890` at its five widths, including breaks that trigger
  reshaping. Only the replacement digits are checked over a half-pixel
  sweep from 0.5 to 180 px and near each prefix’s fit threshold.
  The timed subset assumes left-to-right, single-glyph ASCII clusters,
  single spaces, no offsets and whole words. The driver checks the minimum
  width and line counts. Equivalence is limited to the checked inputs.
  Rust uses slices; the other kernels include a C call. None times the
  general `layout_runs` API. In the measured `inuit-text` revision
  (`6220da4d`), that API allocated two visual-order vectors per nonempty
  line on these inputs, even without reshaping.
  Outside timing, fresh `inuit_text::layout` calls supply each expected line
  count, width, minimum width, height and glyph ID, x position and baseline.
  The driver checks every repetition bit for bit. This excludes initial
  shaping, packing, painting and layout of the containing screen.
- **37-node layout without wrapping.** The driver checks the frozen companion
  IR, context and Geist Regular against `layout.sha256`. Only the 780 × 1688
  screen at scale 2 is timed. Zig and Inauguration implement stretched columns,
  single-child buttons and rows with one spacer. They cannot shrink labels to
  redistribute a row deficit. Before timing, the driver rejects multiline Rust
  text or any coordinate mismatch. Adding 69 px per side to the hut row fits;
  70 px wraps its label. The latter and 640 × 1200 are rejection controls.
  Inauguration imports the
  engine’s [stack arithmetic](../../inaug/layout/stack.in). Both ports pack
  the same nodes and call the same Geist Regular measurer as Rust. The timer
  includes packing, text measurement, placement and output writes. It excludes
  binding, face creation, comparison of all 148 coordinate words per frame
  and controls that vary padding, gap, text, font size or viewport.
  The driver prints buffer capacities separately: a 4 MiB Rust layout arena,
  1,184 bytes of packed nodes and 32 KiB of text scratch per port, and 592
  output bytes per frame for each solver. These are reserved buffers, not
  peak use, total stack size or process memory.
- **Shrinking row.** The ports support only the fixed `shrink.ir` toolbar.
  Before timing, `run.sh` checks its bytes against `layout.sha256` and the
  driver compares all bound nodes with a fresh binding at the same scale.
  The toolbar has three panes with unequal shrink
  factors and minima, a fixed action and a zero-width pane. Seven widths from
  272 to zero points at scales 1, 1.25 and 1.5 cover exact fit, redistribution
  and overflow. At 232 points the first two panes reach their minima on
  successive passes. The driver rejects labels and wrapping before timing.
  Rust runs full `inuit-layout`. The two specialized ports pack the bound
  sizes, distribute the shortage and center each pane. Inauguration imports
  [production shrink](../../inaug/layout/shrink.in) and stack arithmetic;
  Zig computes the shares independently. Each timer includes placement and
  output writes, but excludes binding and the bitwise check of all 28 words
  (screen, row and five children). The driver prints Rust arena use at return
  separately from reserved buffers. The ports need no text arena. The solvers
  cover different scopes, so these times do not rank languages.

## How floats cross the boundary

Inauguration uses `f32` for points, all three paints and layout. The C calls
pass pointers and integers. The ports read and write 32-bit float bits in
memory, so the comparison does not test passing floats in C registers.
See [Inuit in Inauguration](../design/inauguration.md).

## How to repeat it

```sh
sh examples/bench-languages/run.sh
```

Below a one-minute load average of 10 the default is 12 rounds at 100%:
10,000 data calls, 100,000 edits, 100,000 moments, ten million points and
1,000 sets of eight masks, 100 frames per static paint or companion layout,
20,000 four-transition discovery cycles, 100 four-frame cycles per repaint mode,
13,000 cached text reflows, 10,000 wrapped screens
and 10,000 cycles of 21 shrinking layouts.
Under load the script limits the run to
three rounds at 1%. To repeat this size append `{rounds} {percent}` (rounds and percent).

On an Apple Silicon Mac with the Cargo dependencies cached, use an `in`
compiler with `f64_from_bits` and `to_bits` for spring samples. Set
`IN_REVISION` to record its revision alongside the version. The driver
builds the Rust reference with `INUIT_INAUGURATION=off` so it cannot call
the engine's native ports. The Inauguration column links separate libraries.
`IN` and `ZIG` override the compiler paths.
Use `--extract` to regenerate the frozen inputs before a run. The driver
rotates which language starts each round for each workload. It prints
every time, the median and range, and writes this report only after all
checks pass. The build uses `{rust}` (release, native CPU, fat LTO, one
codegen unit), Zig `{zig}` (`ReleaseFast`, LLVM, native CPU) and `{compiler}`
(`native`, `aarch64-apple-darwin`, `static-lib`, `lean`).

The native compiler now emits the loads and stores itself. Earlier runs
with `b77db352` included calls to Rust for those operations.

These are single-threaded batches on a shared Mac. Small gaps may reflect
scheduling. Times include output writes and foreign calls. The ports do less
validation than Inuit. The results do not rank languages, predict frame latency,
or measure GPU work, compilation or the freestanding guest.
