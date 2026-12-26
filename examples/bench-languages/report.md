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
- **Changed companion (full repaint).** Each cycle tints the first panel,
  moves the last label 17 pixels right, clips the third panel at x = 530,
  then restores the original. Each edit starts from the original records.
  Before timing, the driver checks where pixels changed and compares all four
  pictures with Rust. Each timed call repaints the entire opaque scene. The
  driver sums draw time only, clearing before and comparing every pixel after
  each call. This measures neither retained damage nor partial presentation.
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
100 frames per static paint or layout and 100 four-frame changed cycles.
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
