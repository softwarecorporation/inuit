# Benchmarks of languages on Inuit’s work

**Short run, provisional timings: 3 rounds at 1% of the full workload.** Machine load: ` 2:35  up 16 days,  3:03, 1 user, load averages: 20.01 20.80 21.44`.
Every comparison with Rust gave **zero differences**. Each cell gives the
shortest elapsed time and that time divided by Rust’s
shortest time. A ratio below 1 means less time. A dash means no measurement.

| Work | Rust | Zig | Inauguration |
| --- | ---: | ---: | ---: |
| Companion data × 100 | 0.13 ms (1.00×) | 0.05 ms (0.37×) | 0.15 ms (1.11×) |
| Field edit × 1000 | 0.06 ms (1.00×) | 0.01 ms (0.27×) | 0.09 ms (1.62×) |
| 1,000 springs × 1000 moments | 48.03 ms (1.00×) | 43.73 ms (0.91×) | 501.18 ms (10.44×) |
| 100000 points | 3.71 ms (1.00×) | 2.42 ms (0.65×) | 33.98 ms (9.15×) |
| Six rectangles × 1 | 0.95 ms (1.00×) | 0.34 ms (0.36×) | 5.79 ms (6.13×) |
| Whole companion × 1 | 1.26 ms (1.00×) | 0.55 ms (0.43×) | 6.65 ms (5.28×) |
| 37-node layout × 1 | 0.04 ms (1.00×) | — No layout port | 0.03 ms (0.82×) |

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
  `inuit-core::edit`. The ports assume valid input and these field lengths.
- **Springs.** `inuit-anim` samples 1,000 retargeted springs with critical,
  under- and overdamping at up to 100,000 increasing times up to one second.
  A separate pass compares both 64-bit words of every position and velocity
  pair in chunks of 250 moments. The timer excludes setup and comparison.
  Inauguration’s `Float` is 64-bit. The port passes pointers rather than
  floats through C and converts counts using the binary64 representation.
  All inputs are finite and in flight.
- **Layout.** Rust calls `inuit-layout` with the bound 37-node screen.
  Inauguration implements the subset this screen uses. Both measure text
  with Inuit’s Geist Regular face inside the timer. The check compares the
  bits of x, y, width and height for all 37 rectangles. Zig has no layout port.

## How floats cross the boundary

Inauguration uses `f32` for points, both paints and layout. The C calls
pass pointers and integers. The ports read and write 32-bit float bits in
memory, so the comparison does not test passing floats in C registers.
See [Inuit in Inauguration](../design/inauguration.md).

## How to repeat it

```sh
sh examples/bench-languages/run.sh
```

Below a one-minute load average of 10 the default is 12 rounds at 100%:
10,000 data calls, 100,000 edits, 100,000 moments, ten million points and
100 frames per paint or layout. Under load the script limits the run to
three rounds at 1%. To repeat this size append `3 1` (rounds and percent).

On an Apple Silicon Mac with the Cargo dependencies cached, use an `in`
compiler with `f64_from_bits` and `to_bits` for spring samples. Set
`IN_REVISION` to record its revision alongside the version. The driver
builds the Rust reference with `INUIT_INAUGURATION=off` so it cannot call
the engine's native ports. The Inauguration column links separate libraries.
`IN` and `ZIG` override the compiler paths.
Use `--extract` to regenerate the frozen inputs before a run. The driver
rotates which language starts each round for each workload. It prints
every time, the median and range, and writes this report only after all
checks pass. The build uses `rustc 1.98.1 (48a229cea 2026-09-01)` (release, native CPU, fat LTO, one
codegen unit), Zig `0.17.0` (`ReleaseFast`, LLVM, native CPU) and `in 0.9.323`
(`native`, `aarch64-apple-darwin`, `static-lib`, `lean`).

The native compiler now emits the loads and stores itself. Earlier runs
with `b77db352` included calls to Rust for those operations.

These are single-threaded batches on a shared Mac. The minima can come
from different rounds. Small gaps may reflect scheduling. The results
include output writes and foreign calls, and the ports do less validation
than Inuit. They do not rank languages in general, predict frame latency,
or measure GPU work, compilation or the freestanding guest.
