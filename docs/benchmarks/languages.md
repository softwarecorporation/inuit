# Benchmarks of languages on Inuit’s work

**Short run, provisional timings: 3 rounds at 1% of the full workload.** Machine load: ` 3:39  up 13 days,  4:07, 2 users, load averages: 14.26 23.88 25.12`.
Every comparison with Rust gave **zero differences**. Each cell gives the
shortest elapsed time and that time divided by Rust’s
shortest time. A ratio below 1 means less time. A dash means no measurement.

| Work | Rust | Zig | Inauguration |
| --- | ---: | ---: | ---: |
| Companion data × 100 | 0.10 ms (1.00×) | 0.04 ms (0.37×) | 0.19 ms (1.95×) |
| Field edit × 1000 | 0.05 ms (1.00×) | 0.01 ms (0.25×) | 0.08 ms (1.41×) |
| 1,000 springs × 1000 moments | 25.49 ms (1.00×) | 23.36 ms (0.92×) | 303.17 ms (11.89×) |
| 100000 points | 2.47 ms (1.00×) | 2.31 ms (0.93×) | 32.45 ms (13.13×) |
| Six rectangles × 1 | 0.81 ms (1.00×) | 0.26 ms (0.32×) | 7.06 ms (8.69×) |
| Whole companion × 1 | 1.00 ms (1.00×) | 0.42 ms (0.42×) | 7.91 ms (7.92×) |
| 37-node layout × 1 | 0.02 ms (1.00×) | — No layout port | 0.02 ms (0.88×) |

## What ran and what matched

- **Points.** `inuit-soft` computes distance and coverage for up to ten million
  points near or inside 1,024 rounded rectangles. The check compares the
  32 bits of each distance and the integer coverage together.
- **Painting.** All three CPU painters replay the six rectangles alone, then
  all 253 records in drawing order with a 256 × 256 byte mask atlas
  (pages: 1). Each pass starts with the opaque background. The check compares
  all 780 × 1688 pixels after each batch. Glyphs change 35270 pixels.
  These companion measurements used a previous fixture with Geist Regular
  at scale 2. No font work runs inside the paint timer.
- **Data.** Each call parsed that fixture's JSON and read the bindings for
  headings, repeated rows and text.
  These timings cover the old 309-byte output. Only Rust used `inuit-core`’s
  general JSON parser then. Both ports read compact unescaped strings and
  copied decimal digits directly. The current 300-byte benchmark calls the
  same parser from Rust and Inauguration on every timed iteration. `data.in`
  selects fields, traverses arrays and assembles actions through bindings.
  Zig still uses its compact reader. The table predates this change.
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
codegen unit), Zig `0.17.0` (`ReleaseFast`, LLVM, native CPU) and `in 0.9.322`
(`native`, `aarch64-apple-darwin`, `static-lib`, `lean`).

The native compiler now emits the loads and stores itself. Earlier runs
with `b77db352` included calls to Rust for those operations.

These are single-threaded batches on a shared Mac. The minima can come
from different rounds. Small gaps may reflect scheduling. The results
include output writes and foreign calls, and the ports do less validation
than Inuit. They do not rank languages in general, predict frame latency,
or measure GPU work, compilation or the freestanding guest.
