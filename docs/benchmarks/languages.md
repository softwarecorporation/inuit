# Benchmarks of languages on Inuit’s work

**Short run, provisional timings: 3 rounds at 1% of the full workload.** Machine load: ` 2:57  up 16 days,  3:25, 1 user, load averages: 44.14 31.37 27.75`.
Every comparison with Rust gave **zero differences**. Each cell gives the
shortest elapsed time and that time divided by Rust’s
shortest time. A ratio below 1 means less time. A dash means no measurement.

| Work | Rust | Zig | Inauguration |
| --- | ---: | ---: | ---: |
| Companion data × 100 | 0.24 ms (1.00×) | 0.05 ms (0.22×) | 0.18 ms (0.73×) |
| Field edit × 1000 | 0.06 ms (1.00×) | 0.02 ms (0.27×) | 0.18 ms (3.17×) |
| 1,000 springs × 1000 moments | 55.10 ms (1.00×) | 49.14 ms (0.89×) | 622.26 ms (11.29×) |
| 100000 points | 2.98 ms (1.00×) | 2.06 ms (0.69×) | 33.14 ms (11.14×) |
| Six rectangles × 1 | 0.95 ms (1.00×) | 0.35 ms (0.36×) | 6.18 ms (6.49×) |
| Whole companion × 1 | 1.25 ms (1.00×) | 0.55 ms (0.44×) | 6.00 ms (4.80×) |
| 37-node layout × 1 | 0.04 ms (1.00×) | — No layout port | 0.04 ms (0.83×) |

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
  all 242 records in drawing order with a 256 × 256 byte mask atlas
  (pages: 1). Each pass starts with the opaque background. The check compares
  all 780 × 1688 pixels after each batch. Glyphs change 32259 pixels.
  The records and masks come from `CompanionScreen.inui`, `context.json`
  and Geist Regular at scale 2. No font work runs inside the paint timer.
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
- **Layout.** Rust calls `inuit-layout` with the bound 37-node screen.
  Inauguration implements the subset this screen uses. It imports the
  engine's [stack arithmetic](../../inaug/layout/stack.in) for gap counts,
  remaining spacer width and vertical centering. Both measure text
  with Inuit’s Geist Regular face inside the timer. The check compares the
  bits of x, y, width and height for all 37 rectangles. This historical Mac
  run predates [Zig layout](../../examples/bench-languages/layout.zig).
  The current driver keeps the **37-node layout without wrapping**
  (frozen companion, scale 2, 780 × 1688). The shrink comparison accepts only
  the frozen [toolbar](../../examples/bench-languages/shrink.ir) at seven
  widths and three scales. Rust runs full layout; Inauguration
  uses the engine’s shrink solver and Zig distributes the deficit independently.
  Neither row port implements text reflow. The driver rejects it before timing
  and reports scratch use separately from buffer capacities. See the
  [current method](../../examples/bench-languages/report.md).

## How floats cross the boundary

Inauguration uses `f32` for points, both paints and layout. The C calls
pass pointers and integers. The ports read and write 32-bit float bits in
memory, so the comparison does not test passing floats in C registers.
See [Inuit in Inauguration](../design/inauguration.md).

## Memory of four full batches on x86-64 Linux

With the same compilers and cached dependencies, run
`sh examples/bench-languages/run.sh --memory`. This builds a separate binary
under `target/memory` with the `memory` feature. Ordinary timing builds omit
the allocator meter and procfs reads. Each row and language gets a fresh
process. Repeat the command to see process variation.

| Batch | Caller output | Checked against |
| --- | ---: | --- |
| 8,000 glyph masks | 2,949,000 bytes | Every frozen atlas coverage byte in the set |
| 80,000 transitions | 1,280,000 bytes | All four coordinates from production repaint, checked against fresh paint |
| 13,000 cached reflows | 2,668,000 bytes | Every metric and glyph word from fresh layout |
| 10,000 wrapped screens | 5,320,000 bytes | Four rectangles, two text origins, metrics and glyphs from fresh layout |

`baseline` includes arguments and stdout. `prepared` includes fixture creation,
the selected implementation's preflight, reference data and poisoned output.
`calls` ends immediately after the ordinary batch, before comparison.
`dropped` follows successful comparison (`differences=0`) and fixture release.
Subtract baseline live bytes to see what remains. Discovery keeps two full
images and three reference bands for validation; the scan does not create them.

`live_bytes` counts outstanding Rust allocator requests, including unused
space within allocated buffers. `peak_bytes` is the highest such total in
the preceding interval; `requests` counts successful allocations and
reallocations in it. These exclude the checkpoint reads, stack, allocator
overhead and any native allocations bypassing Rust. `rss_kib` samples
`/proc/self/smaps_rollup` only at the four boundaries and can miss spikes.
`process_hwm_kib` is Linux's approximate lifetime `VmHWM`, not a phase peak.
Both include the shared driver and measurement code. Neither ranks languages.

## How to run the current benchmark on Apple Silicon

```sh
sh examples/bench-languages/run.sh
```

Below a one-minute load average of 10 the default is 12 rounds at 100%:
10,000 data calls, 100,000 edits, 100,000 moments, ten million points and
1,000 sets of eight glyph masks, 100 frames per static paint or companion layout,
20,000 four-transition discovery cycles, 100 four-frame cycles per repaint mode,
13,000 cached text reflows, 10,000 wrapped screens
and 10,000 cycles of 21 shrinking layouts.
The mask row times coverage from flattened Geist outlines, excluding atlas
packing and painting. The historical table above predates that row.
The driver compares full and retained painting after a tint, a label shift,
a clip and a restore. All three painters use the same fixed masks and damage
from Rust. The paint timer excludes finding damage and preparing clips.
A separate discovery row times three fixture-specific scans of rectangle
and glyph records. The production Rust repaint supplies the expected regions
outside timing. It is not the Rust scan timed in this row.
The separate text row times 13 combinations of cached Geist runs and widths.
All three benchmark kernels choose their own breaks and glyph positions for
the tested ASCII clusters. Production layout supplies the expected results
outside timing, including extra within-word break checks. See the
[current method](../../examples/bench-languages/report.md) for the checks.
The [wrapped screen](../../examples/bench-languages/wrapped.rs) uses the same
three kernels inside one production Rust layout engine. Two labels share a
column at ten widths, including adjacent floats across each wrap threshold.
Only the cached text computation varies by language. The batch includes the
adapter and placement, but excludes binding, shaping and cache construction.
The historical table above predates these cycles.
Under load the script limits the run to
three rounds at 1%. To repeat this size append `3 1` (rounds and percent).

### Indexing the eight masks on Linux

In a separate Linux x86-64 run, indexing the first possible row of each
segment and packing the scratch arrays reduced Inauguration’s median thread
CPU time by 34.6%. Each call built its own index. All eight outlines fit
the index. Above 255 segments or 64 rows the kernel scans all edges per row.
This run predates the separate full-scan loop and named crossing words.
Its timings and stack sizes describe those earlier builds. It did not
measure the fallback or predict frame time.

| 8,000 masks per batch | Median CPU ms [min–max] | Direct stack bytes | Caller workspace bytes beyond output |
| --- | ---: | ---: | ---: |
| Rust | 61.50 [58.86–64.10] | 936 | 0 |
| Zig | 67.03 [59.39–70.14] | 984 | 0 |
| Inauguration, previous scan | 808.60 [781.68–843.98] | 816 | 1,024 |
| Inauguration, indexed | 528.97 [501.09–549.94] | 864 | 1,024 |

The isolated comparison rotated all four implementations for 12 rounds on
one CPU with Rust 1.101.0, Zig 0.17.0 and `in` 0.9.322 using the driver’s
release settings. All 2,949,000 bytes per batch matched the frozen atlas.
Stack figures come from the linked functions and exclude callees and return
addresses. Rust used the exact output slice as scratch. The standard driver
times elapsed time and includes only the current Inauguration implementation.

### Running on Apple Silicon

On an Apple Silicon Mac with the Cargo dependencies cached, use an `in`
compiler with `f64_from_bits` and `to_bits` for spring samples. Set
`IN_REVISION` to record its revision alongside the version. The driver
builds the Rust reference with `INUIT_INAUGURATION=off` so it cannot call
the engine's native ports. The Inauguration column links separate libraries.
`IN` and `ZIG` override the compiler paths.
Use `--extract` to regenerate the frozen inputs before a run. The driver
rotates which language starts each round for each workload. It prints each
time and writes medians, ratios to Rust’s median and ranges to
`docs/benchmarks/languages-median.md` only after all checks pass.

This historical run used `rustc 1.98.1 (48a229cea 2026-09-01)` (release, native CPU, fat LTO, one
codegen unit), Zig `0.17.0` (`ReleaseFast`, LLVM, native CPU) and `in 0.9.323`
(`native`, `aarch64-apple-darwin`, `static-lib`, `lean`).

The native compiler now emits the loads and stores itself. Earlier runs
with `b77db352` included calls to Rust for those operations.

These are single-threaded batches on a shared Mac. The minima can come
from different rounds. Small gaps may reflect scheduling. The results
include output writes and foreign calls, and the ports do less validation
than Inuit. They do not rank languages in general, predict frame latency,
or measure GPU work, compilation or the freestanding guest.
