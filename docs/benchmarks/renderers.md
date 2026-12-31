# Renderer comparisons on a 320-row screen

## December 31: borrowing replay nodes saved 24.89 µs per unchanged submission

Borrowing the snapshot's nodes instead of copying and relinking them saved
time in all 48 pairs of unchanged `Host::frame` submissions.
**`ScreenFrames` edit submission did not change measurably.** That path
rebuilds the frame with a window present and skips snapshot capture.
We did not measure context changes through `Host::frame`, which capture a
new snapshot on each eligible miss.
These times end at Metal commit, before the GPU wait or presentation.

Each [pair](metal-borrow-pairs.csv) ran the release builds in separate
processes, alternating which ran first. Each process ran the [320-row
trace](#repeat-the-320-row-trace) once. Take the median submission time of
frames 21–140 and separately of frames 161–280. Subtract copy from borrow
within each pair and divide by the copy time for the percentage. Each
column reports its own median; ranges span all paired differences.

| Frames | First | Copy, µs | Borrow, µs | Difference, µs | Change | Difference range, µs | Faster |
| --- | --- | ---: | ---: | ---: | ---: | ---: | ---: |
| Unchanged | Both orders | 43.948 | 18.781 | −24.886 | −56.69% | −37.792 to −12.667 | 48/48 |
| Unchanged | Copy | 43.709 | 18.719 | −24.928 | −56.98% | −37.792 to −21.126 | 24/24 |
| Unchanged | Borrow | 44.073 | 19.271 | −24.855 | −56.53% | −32.584 to −12.667 | 24/24 |
| Edit | Both orders | 189.531 | 190.927 | +1.198 | +0.61% | −49.875 to +44.250 | 22/48 |
| Edit | Copy | 188.281 | 186.594 | −0.708 | −0.35% | −9.146 to +44.250 | 13/24 |
| Edit | Borrow | 191.084 | 191.562 | +2.438 | +1.22% | −49.875 to +41.459 | 9/24 |

The [controls](metal-borrow-controls.csv) are 24 runs that form 12 adjacent
pairs. The nearest-rank 90th percentile of absolute differences was 2.438 µs
unchanged and 4.709 µs edited. Even the smallest unchanged saving exceeded
that threshold. Edit differences changed sign with the order.

At 17:35 UTC on December 31, 2026 the 15-core M5 Pro ran macOS 27.0 with
load averages 6.46, 6.05 and 6.21, 61% free memory and 26.155 GiB free disk.
The benchmark held both job slots. A background process used about one
core. macOS reported no thermal or performance warnings. Both builds used
Inuit `f0abe265`, Rust 1.98.1, standard AppKit bindings and required
Inauguration 0.9.323 (`d43e8499`). Only the candidate borrowed replay nodes.

All 26,976 timed frames matched the expected dimensions and record counts.
Separate PNGs matched byte for byte at frames 140, 279 and 280. Across 28
screens, cold and two repeated draws matched screen trees, layout, 1,455
records and every software and Metal pixel. Five rejected inputs gave the
same error in both comparisons each. All 57 host tests and five replay
tests with Inauguration disabled passed. The freestanding x86-64 build
passed. QEMU found zero differences in 630,216 layout cases, 126 cases of
kind 54 and 223,688 math cases. The additional grid checks passed too.

## December 31: egui and Impeller finished edits sooner than Inuit

Both Metal adapters finished edits sooner than Inuit in **all 24 rounds**.
Inuit submitted edits sooner than Impeller in 19 rounds, but spent longer
waiting for completion. Against egui, Inuit submitted unchanged frames
sooner in every round and edited frames later in every round. CALayer
rendered into a CPU bitmap and took longer on both workloads.

The [96 runs in execution order](toolkits-2026-12-31.csv) cover all 24
orders on one M5 Pro. One-minute load ranged from 8.07 to 9.38 on 15
logical CPUs. Each cell gives the median [minimum–maximum] of 24 run
medians in microseconds.

| Measure, µs | Inuit `4c44f87a` | CALayer | egui 0.29.1 | Impeller `83675ed2` |
|---|---:|---:|---:|---:|
| Edited process CPU | 174 [170–205] | 1,351 [1,324.5–1,877.5] | 59 [56–88] | 177 [172–216] |
| Edit through completion | 618 [603–653] | 1,351 [1,326–1,878] | 383 [376–415] | 542 [381–572] |
| Edited submission | 174 [170–205] | 1,351 [1,326–1,878] | 55 [52–82] | 177 [172–216] |
| Unchanged submission | 49 [48–59] | 1,353 [1,310–2,109] | 57 [53–88] | 170 [164–219] |

Take the median of `100 × (1 − Inuit / reference)` across the 24 pairs.
Negative values mean Inuit took longer. Parentheses count rounds in which
Inuit took less time.

| Reference | Edit CPU (`cpu_us`) | Completion (`completion_us`) | Submission (`edit_us`) |
|---|---:|---:|---:|
| CALayer | +87.19% (24/24) | +54.81% (24/24) | +87.20% (24/24) |
| egui | −193.78% (0/24) | −60.51% (0/24) | −218.45% (0/24) |
| Impeller | +1.43% (18/24) | −14.37% (0/24) | +1.52% (19/24) |

All four ran the [320-row trace](#repeat-the-320-row-trace) offscreen.
Inuit received replacement JSON. The external adapters changed the parsed
label and used Geist at weights 400, 500 and 600. The retained paths rebuilt
only that label's outlines before drawing the viewport. The immediate-mode
path laid out visible rows each frame. These update costs matter: median
edit preparation took 164 µs in Inuit and 7 µs in egui.

- CALayer (macOS 27.0 system framework, QuartzCore 1223.0.14) retained
  shape layers for backgrounds and individual Core Text glyphs. Both wall
  timers stop after `renderInContext:` and bitmap flush. This measures CPU
  rendering, not the onscreen Core Animation compositor.
- egui and egui-wgpu 0.29.1 (MIT or Apache-2.0) used the immediate-mode
  painter and wgpu 22.1.0 on Metal. Submission ends at the last Metal
  commit. CPU includes the return from submit. Completion waits for the
  buffers and `gpu_us` sums their GPU intervals.
- Flutter 3.44.6's standalone Impeller SDK (BSD-3-Clause) drew a display
  list of retained paths into a Metal texture without Dart or widgets.
  Submission ends when the draw call returns. Completion includes a
  same-queue Metal fence with no onscreen presentation. The fence does
  not time the drawing commands, so `gpu_us` is blank here and for CALayer.

All 26,976 frame records passed dimension, timing and count checks. Separate
captures at frames 140, 279 and 280 showed that `!` changed 102 pixels in
Inuit, CALayer and egui, and 96 in Impeller, all beside `Ridge map`. Undo
restored every RGBA byte. Before editing, 74,176 RGB pixels differed from
Inuit for CALayer, 61,227 for egui and 76,074 for Impeller out of 1,316,640.

### The rankings held at lower load, but Impeller and Inuit finished close together

The [second measurement](toolkits-repeat-2026-12-31.csv) used the same
inputs, binaries, harness and 24 run orders. One-minute load ranged from
4.50 to 4.92. All 26,976 frame records passed the same checks.

The median order stayed the same for all four measures. Inuit finished
edits before Impeller in **11 of 24 rounds**, up from zero. Their median
completion times differed by 4.3 µs, down from 76.6 µs. The first run's
consistent Impeller lead did not repeat. Inuit's median GPU interval also
fell from 262.8 to 56.5 µs. These runs do not isolate the effect of load.

| Measure, µs | Inuit `4c44f87a` | CALayer | egui 0.29.1 | Impeller `83675ed2` |
|---|---:|---:|---:|---:|
| Edited process CPU | 173 [170–182] | 1,393 [1,379–1,509] | 60.5 [58–77] | 176 [173.5–186] |
| Edit through completion | 384 [359–611] | 1,395 [1,382–1,511] | 254 [249–411] | 380 [355–538] |
| Edited submission | 173 [170–182] | 1,395 [1,382–1,511] | 56 [54–71] | 176 [173–186] |
| Unchanged submission | 50 [48–52] | 1,393 [1,370–1,477] | 61 [58–81] | 168 [166–176] |

| Reference | Edit CPU | Completion | Submission |
|---|---:|---:|---:|
| CALayer | +87.66% (24/24) | +72.60% (24/24) | +87.66% (24/24) |
| egui | −185.36% (0/24) | −51.26% (0/24) | −207.70% (0/24) |
| Impeller | +2.07% (20/24) | −0.91% (11/24) | +2.05% (22/24) |

## December 31: wgpu submitted edits sooner, Inuit submitted unchanged frames sooner

The wgpu adapter used less CPU and submitted edits sooner than Inuit in all
24 rounds. Inuit submitted unchanged frames sooner in 23. The two paths
spent their time differently: preparing an edit took a median 181 µs for
Inuit and 7 µs for wgpu, while encoding through commit took 12 and 81 µs.
Inuit finished edits sooner than tiny-skia in every round. **Completion
against Vello CPU was inconclusive**: Inuit won 13 rounds and lost 11.

The [96 runs in execution order](renderers-2026-12-31.csv) cover all 24
orders of four renderers in release mode on one M5 Pro. Each cell gives the median
[minimum–maximum] of 24 run medians in microseconds.

| Measure, µs | Inuit `4c44f87a` | wgpu 22.1.0 | tiny-skia 0.12.0 | Vello CPU 0.0.9 |
|---|---:|---:|---:|---:|
| Edited process CPU | 187 [169–348] | 93 [68–253] | 2,349 [2,128–3,008] | 622 [565–875] |
| Edit through completion | 626 [383–1,302] | 484 [271–1,253] | 2,447 [2,132–3,359] | 662 [564–929] |
| Edited submission | 195 [169–413] | 88 [65–256] | 2,447 [2,132–3,359] | 662 [564–929] |
| Unchanged submission | 53 [48–113] | 94 [74–236] | 2,464 [2,112–3,165] | 652 [564–936] |

For each round calculate `100 × (1 − Inuit / reference)` using `cpu_us`,
`completion_us` or `edit_us`, then take the median of the 24 percentages.
Positive values mean Inuit took less time. Parentheses count rounds in
which Inuit took less time.

| Reference | Edit CPU | Completion | Submission |
|---|---:|---:|---:|
| wgpu | −95.53% (0/24) | −27.27% (4/24) | −104.81% (0/24) |
| tiny-skia | +91.67% (24/24) | +72.53% (24/24) | +91.53% (24/24) |
| Vello CPU | +68.74% (24/24) | +0.23% (13/24) | +68.80% (24/24) |

All four used Rust 1.100.1, Geist and the [same trace](#repeat-the-320-row-trace).
Inuit reused the Metal binary from the repeat run below and received
replacement JSON. The three external adapters updated the parsed label,
laid out fixed-height rows, skipped offscreen rows and redrew the viewport.
They used Geist advances without kerning and cached glyph outlines or
meshes. These numbers compare those update paths, including layout and
drawing. They cannot isolate the cost of the rendering libraries.

wgpu (MIT or Apache-2.0) drew Lyon triangles in one offscreen Metal pass
with 4× multisampling. As in Rune, the adapter recorded Metal commits and
waited for all command buffers. Submission ends at the last commit and CPU
includes the return from submit. For tiny-skia (BSD-3-Clause) and single-threaded
Vello CPU (MIT or Apache-2.0, 8-bit pipeline), submission and completion both
end when the CPU finishes rasterizing. Their `gpu_us` cells are empty and
`encode_us` includes painting. No path includes presentation or image readback.

One-minute load before each run ranged from 4.52 to 9.96. All four paths
used more edit CPU in the last 12 rounds than in the first 12 by median.
Inuit's paired completion saving against Vello CPU swung from +1.39% to
−8.17% between halves. The first wgpu process took 37.44 seconds overall,
including startup outside the frame timers. We retained every run.

All 26,976 frames passed the order, size
and extra-record checks, with positive GPU times on both Metal paths.
Separate captures of frames 140, 279 and 280 changed only the punctuation:
102 RGB pixels for Inuit, 96 for wgpu, 97 for tiny-skia and 102 for Vello CPU.
Every undo restored the original PNG byte for byte. Before editing, wgpu,
tiny-skia and Vello CPU differed from Inuit at 75,907, 73,905 and 74,583 pixels.

## December 31: unchanged frames submit 23% faster

Replaying the same screen took **11.10 µs less** through Metal commit in
the median pair. All 24 pairs improved. Preparation fell from 39.41 to
28.29 µs. Metal encoding and commit took 8.74 and 8.80 µs respectively.
Edited frames showed no clear improvement.

| Measure, µs | Before, median [range] | After, median [range] | Paired change, µs | Paired change, % |
|---|---:|---:|---:|---:|
| Unchanged submission | 48.42 [47.90–50.75] | 37.38 [36.75–38.98] | −11.10 | −23.03 |
| Edited submission | 170.48 [168.42–176.44] | 170.97 [168.73–179.54] | +0.48 | +0.28 |
| Edited process CPU | 170.50 [168–176] | 171.00 [169–176.50] | 0.00 | 0.00 |
| Edit through completion | 382.70 [378.12–613.31] | 383.38 [376.96–433.77] | +0.52 | +0.14 |

The [48 runs in order](metal-2026-12-31-replay.csv) alternate which build
ran first in each pair. Both used the [320-row trace](#repeat-the-320-row-trace),
Rust 1.100.1, Inauguration 0.9.323 and offscreen Metal on a shared M5 Pro
(one-minute load 3.99–4.08). Compare `0722a92b` with the replay change here.
Take the median of the 24 differences (after minus before) and separately
of those differences divided by the before value. `prep_us` and `encode_us`
cover unchanged frames. All 13,488 timed frames passed the trace checks.
Separate captures at 140, 279 and 280 matched the previous Inuit build
exactly. The edit changed 102 pixels and the undo restored them.

In ten separate alternating pairs, timers around replay and Metal showed
that restoring 1,612 nodes cost the most: 41.74 µs before and 23.98 µs after.
Restoring classes took 2.43 → 2.44 µs, restoring layout 8.40 → 8.67 µs,
encoding 26.41 → 27.69 µs and committing 7.21 → 7.34 µs. Replay reused the
draw records. These instrumented runs had higher load (7.3–7.4); their
times do not add up to the uninstrumented results above.

The `8d3b9092` binary inlined six string slices. In `4c44f87a` the compiler
instead called `array::try_map` for each node. In a separate 12-round
control, changing only that map to direct slices brought preparation from
53.61 to 49.79 µs, close to the earlier binary's 49.60 µs. Copying the
nodes together and saving seven offsets instead of six pairs brought it
to 37.66 µs in that comparison.

## December 31: reading saved layout nodes on demand cut edit CPU by 1.48%

In a 1 ms profile of 40,000 edits without drawing, building a temporary
vector of previous layout nodes took 112 leaf samples and restoring nodes
took another 151. The host now lends the saved layout and glyph buffers
directly when layout needs a node. The warm edit in the 128-spacer memory
test no longer allocates an 18,864-byte vector.

| Measure | Median paired change | Median interval, µs | Faster pairs of 48 |
|---|---:|---:|---:|
| Edit process CPU | −2.00 µs (−1.48%) | −2.50 to −1.00 | 39 |
| Edit submission | −1.86 µs (−1.40%) | −2.67 to −1.25 | 40 |
| Edit through completion | −1.77 µs (−0.51%) | −3.08 to −1.48 | 37 |
| Unchanged submission | +0.09 µs (+0.19%) | −0.06 to +0.25 | 20 |

The [96 runs](metal-2026-12-31-restore.csv) alternate build order in two
24-pair blocks. Both blocks saved 2 µs of edit CPU. Unchanged submission
was inconclusive (−0.05 and +0.10 µs). Intervals use the 17th and 32nd
sorted paired differences. Process-wide instructions retired increased
0.72% over the whole trace despite the lower edit CPU time.

Both builds used `4e4381b7` with the renderer changes from #16, #18 and
#22 applied. Only the candidate read saved nodes on demand. Both ran the
[320-row trace](#repeat-the-320-row-trace) on offscreen Metal on an M5 Pro
with Inauguration 0.9.323. One-minute load was 4.22–4.41 and 3.77–4.18.
All 26,976 frames passed the trace checks. Separate captures at frames
140, 279 and 280 matched exactly, including the standalone change on main.
The edit changed 102 pixels and undo restored them.

## December 31 UTC: borrowed nodes cut unchanged submission from 40 to 18 µs

Inuit `383e5a6b` submitted unchanged frames sooner than `f0abe265` in all
24 orders of the four builds, then again in all 24 orders of the repeat.
The median paired reductions were 55.75% and 55.30%. `ScreenFrames` edit
submission did not change measurably. Inuit finished edits sooner than
Rune and GPUI in every round of both runs.

Times are medians in µs across 24 processes per build. The first four rows
are the earlier [December 30 UTC comparison](metal-2026-12-31.csv) below.
The [first run](metal-borrow-engines.csv) and [repeat](metal-borrow-repeat.csv)
on December 31 used the same Rune and GPUI binaries as that comparison.
Compare Inuit versions within a run because machine load varies between runs.

| UTC date | Build | Unchanged submission | Edit CPU | Edit through completion |
| --- | --- | ---: | ---: | ---: |
| Dec 30 | Inuit `8d3b9092` | 49 | 178 | 390 |
| Dec 30 | Inuit `4c44f87a` | 50 | 172 | 384 |
| Dec 30 | Rune `1e8b886a` | 215 | 258 | 470 |
| Dec 30 | GPUI 0.3.0 | 1,276 | 1,348 | 1,641 |
| Dec 31 | Inuit `f0abe265` | 40 | 164 | 374 |
| Dec 31 | Inuit `383e5a6b` | 18 | 165 | 375 |
| Dec 31 | Rune `1e8b886a` | 221 | 264 | 476 |
| Dec 31 | GPUI 0.3.0 | 1,301 | 1,394 | 1,654 |
| Dec 31 repeat | Inuit `f0abe265` | 40 | 164 | 375 |
| Dec 31 repeat | Inuit `383e5a6b` | 18 | 164 | 372 |
| Dec 31 repeat | Rune `1e8b886a` | 217 | 264 | 475 |
| Dec 31 repeat | GPUI 0.3.0 | 1,305 | 1,386 | 1,625 |

The December 31 runs started at 17:46 UTC on a 15-core M5 Pro running
macOS 27.0. Load averages were 5.96, 4.98 and 5.34 with 61% free memory.
We repeated the run because Inuit's per-process median edit GPU time
ranged from 52 to 240 µs. The repeat started at 5.63, 5.08 and 5.36 with
62% free memory. Neither start showed a thermal or performance warning.
We kept every round, including a GPUI repeat that took 3,413 µs through
edit completion. All builds used Rust 1.100.1 (LLVM 23.1.8). Both new Inuit
builds used Inauguration 0.9.323 (`d43e8499`). The pinned Rune revision
is [11 commits ahead of `10a7c672`](https://github.com/anomalyco/rune/compare/10a7c672...1e8b886a).

All 53,952 timed frames passed the [trace checks](#repeat-the-320-row-trace).
Each Inuit build produced 359 records, Rune 360 and GPUI 383, plus one on
each edit. Separate captures verified the edit changed 102 RGB pixels in
each Inuit build, 121 in Rune and 98 in GPUI. Undo restored every pixel.
The two Inuit builds matched at frames 140, 279 and 280. The engines use
different update paths and rasterizers. Completion includes the GPU wait
and excludes presentation and readback.

## December 31: the edit saving and unchanged-frame cost repeated

Copying saved nodes reduced edit CPU by **4.65%** in the repeat run.
Inuit `4c44f87a` used less CPU than `8d3b9092` in 23 of 24 rounds and tied
in one. Preparation fell from 169 to 162 µs, while encoding stayed at 9 µs.
Edits finished sooner in 19 rounds. Unchanged frames took **1.88 µs longer**
to submit in the median pair.

| New Inuit minus old Inuit | Median paired change, µs | Median paired change, % [range] | Faster / tied / slower |
|---|---:|---:|---:|
| Edited process CPU | −8.25 | −4.65 [−10.70 to 0.00] | 23 / 1 / 0 |
| Edit through completion | −7.92 | −1.77 [−4.46 to +9.80] | 19 / 0 / 5 |
| Unchanged submission | +1.88 | +3.90 [−1.10 to +9.25] | 4 / 0 / 20 |

The [96 runs in execution order](metal-2026-12-31.csv) cover all 24 orders
on the same M5 Pro. One-minute load ranged from 4.72 to 5.19. For each
round, subtract the old value from the new one and divide by the old value
for the relative change. Take the median of each series separately. The
table below shows each build's median [minimum–maximum] across 24 runs.

| Measure | Inuit `8d3b9092` | Inuit `4c44f87a` | [Rune `1e8b886a`](https://github.com/anomalyco/rune/commit/1e8b886a0770d29dbcf9d014a9925afad739d33f) | GPUI 0.3.0 |
|---|---:|---:|---:|---:|
| Edited process CPU, µs | 178 [176–194] | 172 [167–180] | 258 [252–278] | 1,348 [1,326–1,408] |
| Edit through completion, µs | 390 [384–626] | 384 [376–608] | 470 [463–662] | 1,641 [1,619–1,717] |
| Unchanged submission, µs | 49 [46–51] | 50 [49–52] | 215 [212–228] | 1,276 [1,254–1,320] |

All four builds used Rust 1.100.1 (LLVM 23.1.8). We rebuilt Rune and reused
the December 30 GPUI and Inuit binaries. Both Inuit builds used Inauguration
0.9.323. All 26,976 frames passed the [320-row trace](#repeat-the-320-row-trace)
checks. Both Inuit builds matched pixel for pixel on frames 140, 279 and 280.
The edit changed 102 pixels in Inuit, 121 in Rune and 98 in GPUI. Each undo
restored the original image. These offscreen paths update different inputs
and rasterize differently. Completion includes the GPU wait and excludes
presentation and readback.

These results cover the 16:28 UTC run on December 30 (December 31 locally).
The [earlier matched run](metal-2026-12-30.csv) remains below. We also kept
the 16:15 UTC run locally for comparison because it overlapped another
benchmark. With the same binaries under that load, edit CPU fell 3.95%,
completion time fell 2.04% and unchanged submission time rose 4.34%.

## December 31: skipping reused nodes cut edit CPU by 7.9%

The host used less CPU in 23 of 24 pairs when saving the next frame.
Preparation fell from 163.09 to 150.19 µs. Encoding and committing the
Metal commands took 10.28 and 10.05 µs. Unchanged frames showed no clear
difference. They use a separate headless replay path.

| Measure, µs | Before, median [range] | After, median [range] | Median paired change | Faster pairs |
|---|---:|---:|---:|---:|
| Edited process CPU | 174.00 [161–178] | 160.50 [149–166] | −14.00 µs (−7.90%) | 23 |
| Edited submission | 173.45 [160.44–178.33] | 160.45 [148.46–166.00] | −13.74 µs (−8.02%) | 23 |
| Edit through completion | 606.84 [370.35–619.50] | 592.12 [359.65–605.58] | −13.48 µs (−2.22%) | 20 |
| Unchanged submission | 48.93 [46.29–51.27] | 49.32 [47.38–51.23] | −0.10 µs (−0.21%) | 13 |

The [48 runs in order](metal-2026-12-31-save.csv) alternate which build
ran first. Compare `17891060` with only the change to `Retained::save`.
For each pair subtract before from after, then divide by before for the
percentage. Take the two medians independently. Both release builds used
Rust 1.100.1, Inauguration 0.9.323 and the [same trace](#repeat-the-320-row-trace)
on an M5 Pro at one-minute load 3.51–3.55. All 13,488 frames passed the
trace checks. Metal captures of frames 140, 279 and 280 matched across
builds. The edit changed 102 pixels and the undo restored them.

In a separate instrumented run, all 120 measured edits took the string
update and rebind paths. Layout took the most time (107 µs), but the scene
save also copied each 496-byte node before checking whether layout reused
it. A 1 ms profile of 40,000 alternating updates without Metal drawing
found 176 leaf samples in that copy. Those updates emitted 14,380,000
records. The release binary now branches on reuse before loading either
the screen node or its layout.

## December 30: copying saved nodes cut edit CPU by 4.5%

Edited frames used less process CPU through Metal commit in **all 24 pairs**.
The median saving was 4.48%, ranging from 1.12% to 9.47%. Most of the time
saved came before encoding, where the median fell from 170 to 162 µs.
Unchanged frames took **2 µs longer** to submit, with a slowdown in 23 pairs.
Peak RSS rose by 0.1 MiB. The GPU showed no consistent change.

A separate 1 ms profile of 10,000 alternating edits without drawing found
391 leaf samples initializing nodes in `Bindings::rebind`. Inuit now copies
the saved nodes into frame scratch in one operation, then restores strings,
classes and scroll offsets. Neither the saved nodes nor the new frame keep
references into the old frame. The initialization loop disappeared from the
second profile. Both profiles produced 3,595,359 draw records.

The [96 runs in execution order](metal-2026-12-30.csv) cover all 24 orders
of four release builds on one M5 Pro. The one-minute load ranged from 6.65
to 7.82. Every four rounds put each build in each position once and each
ordered pair of builds next to each other once within a round. CPU savings
were 4.64% when the new Inuit ran first in its pair and 4.47% when it ran
second. Each cell is the median [minimum–maximum] of 24 run statistics.

| Measure | Inuit `8d3b9092` | Inuit `4c44f87a` | Rune `9f5126a8` | GPUI 0.3.0 |
|---|---:|---:|---:|---:|
| Unchanged submission, µs | 48 [47–54] | 50 [49–52] | 216 [213–227] | 1,278 [1,267–1,307] |
| Edited submission, µs | 179 [178–189] | 171 [169–179] | 260 [255–278] | 1,347 [1,336–1,479] |
| Edited submission p95, µs | 199 [188–432] | 189 [182–210] | 289 [279–349] | 1,454 [1,410–2,115] |
| Edited process CPU, µs | 179 [178–190] | 172 [169–179] | 260 [256–278] | 1,344 [1,332–1,454] |
| Edited GPU, µs | 56 [56–263] | 57 [56–263] | 48 [48–224] | 120 [120–121] |
| Edit through completion, µs | 390 [385–630] | 381 [378–600] | 474 [460–673] | 1,640 [1,618–1,790] |
| Trace instructions, millions | 966 [965–975] | 940 [939–946] | 1,795 [1,794–1,843] | 8,173 [8,163–8,185] |
| Peak RSS, MiB | 30.4 [30.2–30.5] | 30.5 [30.4–30.6] | 46.0 [45.9–46.5] | 41.4 [41.2–41.6] |
| Peak footprint, MiB | 100.8 [100.6–100.8] | 100.8 [100.7–101.0] | 103.8 [103.6–104.3] | 108.1 [107.9–108.4] |

For each round calculate `100 × (1 − new cpu_us / old cpu_us)` and take
the median across rounds. The same calculation for `completion_us` gave a
1.93% reduction, with 22 wins. Completion includes the GPU wait. It excludes
presentation and readback. All 26,976 frames passed the order, dimensions,
positive GPU time and extra-record checks, including the runs with long waits.

All four builds used Rust 1.100.1, Geist, offscreen Metal and the
[same 320 rows](#repeat-the-320-row-trace). Both Inuit builds linked all 35
Inauguration files with compiler 0.9.323. Inuit replaced the JSON, Rune
toggled view state and GPUI updated the parsed label. Separate captures of
frames 140, 279 and 280 matched exactly between Inuit builds. Only the `!`
changed: 102 RGB pixels in Inuit, 121 in Rune and 98 in GPUI. Each undo
restored the original pixels. The unedited Rune and GPUI images differed from
Inuit at 57,086 and 107,617 pixels respectively. Compare the cost of these
update paths, not identical rasterization or screen presentation.

## December 31: sharing sibling size calculations cut edit CPU by 2.25%

The same cross-axis size calculation accounted for 173 leaf samples in a
1 ms profile of 40,000 alternating edits without drawing. A stack now
reuses the last offer for siblings with the same requested size, stretch
and margins. Each child still applies its own minimum and maximum.

| Measure, µs | Before, median [range] | After, median [range] | Median paired change | Faster pairs |
|---|---:|---:|---:|---:|
| Edited process CPU | 169 [163–199.50] | 165 [159–190.50] | −3.75 µs (−2.25%) | 21 |
| Edited submission | 169 [162.88–199.73] | 164.74 [159.52–190.92] | −3.69 µs (−2.22%) | 21 |
| Edit through completion | 449.29 [375.31–638.73] | 398.26 [369.75–616.71] | −4.32 µs (−1.15%) | 17 |
| Unchanged submission | 51.41 [47.25–52.04] | 49.88 [46.75–53.23] | −0.29 µs (−0.59%) | 13 |

The [48 runs in order](metal-2026-12-31-cross.csv) compare `17891060` with
only the change to sibling sizing. Each pair reverses the preceding order.
Take the median of the 24 differences (after minus before) and separately
of the percentages relative to before. GPU waits varied widely, so the
difference between the two completion medians overstates the paired gain.
Unchanged submission showed no consistent change.

Both release builds ran the [320-row trace](#repeat-the-320-row-trace) on
offscreen Metal with Rust 1.100.1 and Inauguration 0.9.323 on an M5 Pro.
One-minute load was 7.28–7.53. All 13,488 timed frames passed the trace
checks. Separate captures of frames 140, 279 and 280 matched exactly across
builds. The edit changed 102 pixels and the undo restored them.

## December 28: less CPU work before Metal submission

Inuit used **13.9% less process CPU per update** through Metal commit in
this 320-row trace of alternating edits and undos. CPU time fell in 15 of
16 paired rounds. Submission time fell in 14, with a median reduction of
24.4%. Across the whole trace, Inuit retired 4.4% fewer instructions in the
median pair and fewer in every round.

The size of the gain varied with run order. The median CPU reduction was
9.4% in the eight rounds that ran the old Inuit build first and 26.8% in
the eight that ran it second. Omitting any one round left the median CPU
reduction between 10.6% and 17.2% and the submission reduction between
23.7% and 25.2%.

Time through GPU completion fell in 13 pairs, with a median reduction of
26.6%. The GPU itself took about the same time. The wait after submission
varied enough that an earlier 16-round run on `b61d9a1f` showed no clear
completion gain, even though it also used less CPU (9.8%). Neither run
measured presentation to a screen.

Each round ran two Inuit revisions, Rune and GPUI once each, rotating and
reversing their order. All four used release builds, Rust 1.100.1, Geist,
offscreen Metal and the [same 320 rows](#repeat-the-320-row-trace). Both
Inuit builds required Inauguration 0.9.323. The shared M5 Pro's one-minute
load average ranged from 12 to 37. Each cell gives the median and range of
16 run statistics, including stalls.

The [64 runs in execution order](metal-2026-12-28.csv) include the load
before each run. To reproduce the CPU reduction, pair the two Inuit rows
in each round and compute `100 × (1 − new cpu_us / old cpu_us)`. Take the
median of those 16 percentages. Dividing the table medians gives a different
answer. The same calculation uses `edit_us` for submission, `completion_us`
for completion and `instructions_millions` for the whole trace.

| Measure | Inuit `64df92fb` | Inuit `698c352d` | Rune `076336d7` | GPUI 0.3.0 |
|---|---:|---:|---:|---:|
| Unchanged submission, µs | 166 [128–210] | 145 [109–177] | 894 [506–1,481] | 4,671 [2,624–6,133] |
| Edited submission, µs | 876 [502–1,201] | 581 [425–896] | 1,434 [597–2,257] | 5,254 [2,920–7,753] |
| Edited submission p95, µs | 2,562 [1,102–6,700] | 1,622 [679–4,534] | 4,260 [1,239–38,089] | 19,691 [3,776–76,098] |
| Edited process CPU, µs | 665 [470–805] | 541 [390–628] | 1,081 [578–1,332] | 3,758 [2,673–4,034] |
| Edited GPU, µs | 266 [264–268] | 264 [264–266] | 432 [429–433] | 124 [123–126] |
| Edit through completion, µs | 2,137 [1,192–4,458] | 1,231 [996–2,340] | 2,866 [1,354–3,983] | 7,026 [3,680–10,863] |
| Trace instructions, millions | 1,022 [1,009–1,034] | 976 [965–990] | 1,790 [1,756–1,834] | 8,261 [8,239–8,299] |
| Peak RSS, MiB | 31.1 [30.0–31.6] | 31.2 [30.3–31.6] | 45.6 [45.0–45.9] | 42.4 [41.8–43.2] |
| Peak footprint, MiB | 101.6 [100.4–103.4] | 101.5 [100.6–103.9] | 103.5 [103.1–103.7] | 109.3 [108.6–110.0] |

Inuit received replacement JSON. Rune toggled view state and GPUI updated
one parsed label. Submission ends at commit. Completion includes the wait
for submitted commands, excluding presentation and readback. GPUI used
its headless Metal renderer, unlike the earlier windowed comparison below.
These times describe this edit and each program's update path.

All 17,984 frames passed the order, dimensions, positive GPU time and
one-extra-record checks. Separate captures of frames 140, 279 and 280
matched exactly between Inuit revisions. The edit changed 102 RGB pixels
in Inuit, 121 in Rune and 98 in GPUI, all at the punctuation. Each renderer
restored its original pixels on undo. The unedited Rune and GPUI images
differed from Inuit at 57,086 and 107,617 pixels respectively.

A separate 1 ms sample of 10,000 alternating edits without drawing found
909 leaf samples in `restore_node`, 328 in node initialization during
`Bindings::rebind` and 324 in JSON string escaping. Inuit now reuses the
serialized frame for consecutive edits to one plain string, checks UTF-8
once per document and combines layout restore lookups. Node initialization
led the follow-up profile on `d6fe83c3`. JSON escaping fell below the
five-sample reporting threshold. In the Metal runs, median time per edit
before encoding fell from 750 to 502 µs. Encoding took 89 and 79 µs.
The comparison includes the native box and inset changes, so it cannot
separate their cost from the savings on these paths.

## December 31: skipping unused height limits cut edit CPU by 8.13%

With [sibling offers](https://github.com/softwarecorporation/inuit/pull/18)
already shared, a 1 ms profile of 40,000 edits without drawing still showed
204 samples under one `child_room_of` call site. On each of 139 warm edits,
324 of 342 calls computed remaining height for children measured at content
height. Only fill heights and scrolling boxes use that limit in a column.

| Measure | Median paired change | Faster pairs out of 48 |
|---|---:|---:|
| Edit process CPU | −13.00 µs (−8.13%) | 46 |
| Edit submission | −12.63 µs (−7.93%) | 46 |
| Edit through completion | −13.25 µs (−3.57%) | 44 |
| Unchanged submission | +0.17 µs (+0.35%) | 20 |

Unchanged submission was inconclusive. The 17th and 32nd sorted paired
differences give a distribution-free median interval of −0.17 to +0.37 µs
assuming independent pairs. The two 24-pair blocks gave +0.04 and +0.24 µs.

The [96 runs](metal-2026-12-31-room.csv) alternate order within each block.
Both builds used `17891060` with the layout change from `0000429b`; only
the second skipped unused height limits. The [320-row trace](#repeat-the-320-row-trace)
ran on offscreen Metal on an M5 Pro with Inauguration 0.9.323. One-minute
load was 3.27–4.13. All 26,976 frames passed the trace checks. Separate
captures of frames 140, 279 and 280 matched exactly, including a build
without sibling reuse. The edit changed 102 pixels and undo restored them.

## December 28: all three renderers edited the same row

Median edit submission took **864 µs for Inuit, 1,439 µs for Rune and 6,445 µs
for GPUI**. Inuit and Rune overlapped in wall time but not in process CPU.
The shared M5 Pro was busy (one-minute load 311–327). Do not compare these
times with the lightly loaded revision comparison below.

Two sets of six release runs rotated the starting renderer each round. The
edit medians in the first set were 847, 1,364 and 6,383 µs respectively;
the repeat gave 864, 1,524 and 6,445 µs. Each cell below gives the median
and full range of the 12 run statistics, including stalls.

| Measure | Inuit `a808eedc` | Rune `034ff887` | GPUI 0.2.2 |
|---|---:|---:|---:|
| Unchanged submission, µs | 172 [141–254] | 922 [843–1,485] | 6,175 [6,001–7,099] |
| Edited submission, µs | 864 [654–1,414] | 1,439 [1,145–2,359] | 6,445 [6,052–6,915] |
| Edited submission p95, µs | 3,196 [1,560–25,366] | 4,553 [2,090–37,108] | 8,811 [7,339–10,806] |
| Edited process CPU, µs | 724 [617–836] | 1,241 [1,074–1,406] | 6,553 [6,320–6,857] |
| Edited GPU, µs | 265 [183–268] | 430 [185–433] | 317 [223–318] |
| Peak RSS, MiB | 31.1 [30.1–31.3] | 45.3 [44.8–45.9] | 63.4 [62.6–63.9] |
| Peak footprint, MiB | 101.6 [100.6–101.8] | 103.4 [102.8–104.0] | 124.3 [123.4–125.2] |

All three used Rust 1.100.1, Geist and the [same Atlas input](#repeat-the-320-row-trace).
Inuit accepted replacement JSON, Rune toggled view state and GPUI updated
the parsed label. The external harnesses timed Metal commits. GPUI used a
window with drawable wait subtracted; the others rendered offscreen. These
measurements exclude presentation. All 10,116 frames passed the sequence,
780 × 1,688 size, positive GPU time and one-extra-record edit checks.

Separate captures showed `Ridge map!` in all three. Only the punctuation
area changed (102, 121 and 101 RGB pixels respectively). Inuit and Rune
restored their original pixels exactly. GPUI captured only the edit and undo.
The unedited Rune and GPUI images differed from Inuit at 80,667 and 93,950
pixels respectively, so the matching workload does not imply pixel parity.

Inuit spent a median 109 µs from encoding to commit on edited frames.
A separate 1 ms sampling profile of a 10,000-edit loop with drawing disabled
found 144 leaf samples in `restore_node`, 111 in JSON string escaping and
96 in node initialization during `Bindings::rebind`. Rebuilding unchanged
rows and serializing the document are candidates for a controlled experiment.
These samples do not measure the savings from skipping either operation.

## December 31: Skia came closest to Inuit on edit completion

Inuit submitted edits 30.14% sooner than the Skia adapter, but its lead
fell to **4.64% through completion**. Skia spent less time executing on
the GPU in 23 rounds. ThorVG submitted edits sooner than CPU-only raqote
in every round, yet finished them later in every round.

The [96 runs in execution order](paths-2026-12-31.csv) cover all 24 orders
of four release builds on one M5 Pro. One-minute load ranged from 4.36 to
5.36 on 15 logical CPUs. Each entry is the median [minimum–maximum] of
24 run medians in microseconds.

| Measure, µs | Inuit `4c44f87a` | Skia via skia-safe 0.159.0 | ThorVG 1.1.4 | raqote 0.8.5 |
|---|---:|---:|---:|---:|
| Edited process CPU | 171 [164–177] | 245 [237–286] | 403.5 [391–706.5] | 1,593.5 [1,572–1,634.5] |
| Edit through completion | 606 [377–619] | 632 [456–665] | 1,866 [1,857–2,152] | 1,594 [1,572–1,635] |
| Edited submission | 171 [164–176] | 244 [237–288] | 349 [341–619] | 1,594 [1,572–1,635] |
| Unchanged submission | 49 [48–52] | 245 [237–255] | 347 [329–414] | 1,594 [1,582–1,689] |

For each metric, take the median of `100 × (1 − Inuit / reference)` across
matched rounds. Positive values mean Inuit took less time. Parentheses
count the rounds in which Inuit took less time.

| Reference | Edit CPU (`cpu_us`) | Completion (`completion_us`) | Submission (`edit_us`) |
|---|---:|---:|---:|
| Skia | 30.33% (24/24) | 4.64% (23/24) | 30.14% (24/24) |
| ThorVG | 57.38% (24/24) | 67.47% (24/24) | 50.80% (24/24) |
| raqote | 89.27% (24/24) | 61.95% (24/24) | 89.26% (24/24) |

Inuit received replacement JSON in the [320-row trace](#repeat-the-320-row-trace).
The external adapters changed the parsed label, laid out fixed-height rows
with Geist advances and no kerning, and redrew visible paths from cached
outlines. These timings include those different update paths. Process CPU
includes the return from drawing and submission, before the explicit wait.
No timing includes presentation or pixel readback.

Skia (BSD, via MIT-licensed skia-safe) used Ganesh on Metal. Submission ends
at the last Metal commit, completion waits for all buffers, and `gpu_us`
sums their GPU intervals. ThorVG (MIT) used WebGPU over Metal through
wgpu-native 29.0.1.1 (MIT or Apache-2.0). Submission ends at the last
queue submit and completion includes a blocking device poll. Its timestamp
queries returned zeros in preflight, so the timed build omitted them and
left `gpu_us` blank. For raqote (BSD-3-Clause), CPU rasterization ends
both wall timers and there is no GPU interval.

All 26,976 frame records passed dimension, timing and draw-count checks.
Separate captures at frames 140, 279 and 280 showed that `!` changed 102
pixels in Inuit and 96 in each adapter in the same second-row region. Undo
restored every RGBA byte. Before editing, 75,805 RGB pixels differed from
Inuit for Skia, 75,918 for ThorVG and 75,480 for raqote out of 1,316,640.

## December 28: the 320-row edit took less CPU time

Twelve pairs of release runs on the same M5 Pro alternated which revision
went first. Both used Rust 1.98.1, Inauguration 0.9.322 with required linkage,
and the [same input bytes](#repeat-the-320-row-trace). The one-minute load
average ranged from 7.7 to 8.3. Each cell gives the median of the run
statistics and their range. Submission ends at Metal commit, before display.

| 320-row trace | `f6c6fa7d` rerun | `d881d153` |
|---|---:|---:|
| First submission, ms | 32.1 [29.7–34.1] | 32.3 [29.9–36.7] |
| Unchanged submission, µs | 49.8 [48.7–50.0] | 49.5 [47.6–49.8] |
| Edited submission, µs | 256 [253–259] | 203 [200–208] |
| Edited submission p95, µs | 402 [286–547] | 248 [222–448] |
| Edited process CPU, µs | 256 [253–260] | 203 [201–208] |
| Edited GPU, µs | 54.7 [54.6–54.8] | 54.8 [54.6–55.0] |
| Peak RSS, MiB | 32.4 [31.6–32.6] | 29.6 [29.5–29.8] |
| Peak footprint, MiB | 103.0 [102.2–103.1] | 100.0 [100.0–100.2] |

Edited submission, peak RSS and peak footprint fell in all 12 pairs. Most of
the time difference came before Metal encoding: 246 µs versus 193 µs. Encoding
took about 10 µs on both builds. All 6,744 timed frames passed the sequence,
size, record count and GPU checks. Separate captures matched across builds.
The edit changed 102 pixels and undoing it restored the original PNG exactly.
The December 26 run below had a higher load, so its 640 µs is a poor baseline
for attributing the change to code.

## December 31: Inuit finished edits sooner, SpriteKit submitted unchanged frames sooner

Inuit used less CPU, submitted sooner and finished sooner on edits in all
24 rounds against each adapter. SpriteKit submitted unchanged frames in
41 µs versus Inuit's 51 µs and led in every round on that measure.

The [96 runs in execution order](compositors-2026-12-31.csv) cover all 24
orders on an M5 Pro with 15 logical CPUs running macOS 27.0. One-minute
load ranged from 3.86 to 4.58. Each cell gives the median [minimum–maximum]
of the 24 run medians in microseconds.

| Measure, µs | Inuit `4c44f87a` | SpriteKit 53.0.2 | Core Image 1667 | Pixman 0.46.4 |
|---|---:|---:|---:|---:|
| Edited process CPU | 172 [170–180] | 200 [196–213.5] | 1,915 [1,868.5–1,990] | 435 [428–444.5] |
| Edit through completion | 383 [381–394] | 409 [404–440] | 2,832 [2,712–2,914] | 435 [428–445] |
| Edited submission | 172 [170–180] | 200 [196–214] | 1,803 [1,757–1,873] | 435 [428–445] |
| Unchanged submission | 51 [49–52] | 41 [39–42] | 541 [512–583] | 402 [397–417] |

The paired savings below are the median of `100 × (1 − Inuit / reference)`
across rounds. Parentheses count rounds in which Inuit took less time.

| Reference | Edit CPU | Completion | Submission |
|---|---:|---:|---:|
| SpriteKit | +13.89% (24/24) | +6.06% (24/24) | +14.13% (24/24) |
| Core Image | +91.01% (24/24) | +86.43% (24/24) | +90.45% (24/24) |
| Pixman | +60.57% (24/24) | +11.74% (24/24) | +60.56% (24/24) |

All four ran the [320-row trace](#repeat-the-320-row-trace) offscreen.
Inuit received replacement JSON. The three adapters kept separate bitmap
tiles for visible labels, tags and backgrounds. They drew Geist with Core
Text, rebuilt only the edited label's tile and composited the whole viewport
each frame. These times include each adapter's update path.

SpriteKit and Core Image are macOS system frameworks. SpriteKit retained
sprites in an `SKRenderer` scene. Core Image assembled an image graph each
frame. Both submitted to Metal. Submission ends at command buffer commit,
completion includes the wait, and GPU time comes from the buffer timestamps.
Pixman (MIT) used CPU source-over compositing. Both wall timers stop when
the bitmap is ready and `gpu_us` is blank.

All 26,976 frames passed timing, size and count checks. Separate captures
at frames 140, 279 and 280 showed that adding `!` to `Ridge map` changed
102 pixels in each renderer, two pixels farther right in the adapters.
Undo restored every RGBA byte. Before editing, 83,631 RGB pixels differed
from Inuit for SpriteKit and Pixman and 83,633 for Core Image out of 1,316,640.

## December 28: software rendering improved on two screens

Eight more alternating pairs ran the [stage benchmark](../../crates/inuit/examples/bench.rs).
These times cover `inuit_render` from empty scratch. The [history](history.json)
records the last run on `d881d153` and keeps earlier measurements. The charts
show the shortest samples from that run.

| Software render, µs | `f6c6fa7d` rerun [range] | `d881d153` [range] | Recorded median / minimum |
|---|---:|---:|---:|
| [Companion](companion.svg) | 1,109 [1,072–1,156] | 1,012 [1,008–1,028] | 1,012 / 963 |
| [Panel](panel.svg) | 278 [277–280] | 237 [236–239] | 238 / 232 |
| [Keycap](keycap.svg) | 25.8 [25.6–25.9] | 25.7 [25.5–25.8] | 25.8 / 24.0 |

Companion and panel rendered faster in every pair. Keycap ranges overlapped.
One smaller edit regressed: the companion's `changed` stage, which updates
the example data and builds records without GPU submission, rose from 17.9 µs
[17.7–18.1] to 19.6 µs [19.4–19.7] in all eight pairs. The full three-screen
process peaked at 66.3 MiB RSS [65.2–66.4] and 130.6 MiB footprint [130.5–130.6].
Both ranges overlap those of the rerun, 65.1 MiB [65.0–66.2] and 130.5 MiB
[130.4–130.6], respectively.

## December 31: tracking only bound strings cut edit CPU by 2.69%

A 1 ms sample during 40,000 alternating edits without drawing found 237
samples in stack layout and 131 in `Bindings::rebind` itself. Rebinding
also spent 216 samples in one memory copy and 172 in `inuit-binding-edit`.
When a label changed length, the matcher visited even nodes without a
binding. It now updates offsets only for bound strings. The host uses the
same compact list to find which nodes need layout again.

| Measure | Median paired change | Faster pairs out of 48 |
|---|---:|---:|
| Edit process CPU | −3.75 µs (−2.69%) | 38 |
| Edit submission | −3.79 µs (−2.76%) | 38 |
| Edit through completion | −3.62 µs (−1.03%) | 39 |
| Unchanged submission | +0.06 µs (+0.12%) | 23 |

The two 24-pair blocks saved 2.33% and 2.86% of edit CPU. Unchanged
submission was inconclusive (−0.39 and +0.15 µs). The whole process
retired fewer instructions in every pair, a median reduction of 1.68%.

The [96 runs](metal-2026-12-31-bindings.csv) alternated order on an M5 Pro
with offscreen Metal and Inauguration 0.9.323. Both builds used `4b5f0526`
with the code changes from `128549bb`, `0000429b`, `ed1f96d9` and `80049918`.
One-minute load ranged from 3.64 to 4.39. All 26,976 frames passed the
[320-row trace](#repeat-the-320-row-trace) checks. Captures of frames 140,
279 and 280 matched exactly, including the change alone on `4b5f0526`.
The edit changed 102 pixels and undo restored all of them.

## Stationary selection on Linux

This separate [320-button list](../../examples/bench-selection/list.inui)
measures a change from no selection to one blue rectangle, without scrolling.
From the repository root, with the Inauguration compiler on `PATH`, Python 3,
Xvfb, xauth and ImageMagick's `import`, run:

```sh
xvfb-run -a -s '-screen 0 780x1688x24 -noreset -nolisten tcp' python3 examples/bench-selection/run.py
```

The [release client](../../crates/inuit/examples/selection.rs) sends hover,
down and up through `ScreenFrames`, rebuilds the JSON after the click and
draws at 2×. Each cycle selects and clears the same row. Repeat row 2 for
15 cycles, alternate 9 and 2 for 30, then repeat 9 for 15 (zero-based).
Each pattern has 30 selections and 30 clears, equally split between targets.
The middle block always alternates, so order and warm-up can affect the result.

The [driver](../../examples/bench-selection/run.py) requires one matching click
per tap and checks every RGB pixel of the X root against independently drawn
rectangles at startup and after every tap. Each change covers exactly 200 × 100
pixels. This checks visible differences, not bytes transferred. Only a complete
run prints JSON. `select_cpu_ns` sums client process CPU for the 30 selections
of each pattern. `frames` also records clears. CPU includes pipe handling,
input, data, rendering and X11 submission, excluding startup, server and reader.
`root_ns` includes scheduling and the external screenshot command through the
first matching readback. It bounds X server visibility, **not presentation**.
The next tap waits for verification. After the final clear, `memory_kib` gives
Linux's approximate peak RSS (`VmHWM`) and retained `Rss` and `Pss` from
`smaps_rollup` for the whole client. Record driver availability when comparing
runs: Xvfb alone does not force software painting.

## December 26 Inuit run

Five release runs of `f6c6fa7d` on the M5 Pro used the current hiking data.
The one-minute load average was 17.02. The table gives medians across runs
and the range of each statistic. All 1,405 timed frames passed the sequence,
dimensions, draw count and GPU checks. Separate captures changed 102 pixels
and restored the original PNG byte for byte.

| Measure | Median [range] |
|---|---:|
| First submission, ms | 41.4 [31.7–50.1] |
| Unchanged submission, µs | 111 [97–122] |
| Edited submission, µs | 640 [546–722] |
| Edited submission p95, µs | 1,368 [1,289–1,614] |
| Edited process CPU, µs | 618 [538–686] |
| Edited GPU, µs | 255 [255–256] |
| Peak RSS, MiB | 31.7 [31.6–32.5] |
| Peak footprint, MiB | 102.3 [102.1–103.1] |

The edit took 50 µs longer than the December 25 median, while peak RSS and
footprint were 1.0 and 1.1 MiB lower. The input and edit changed, and the
ranges overlap. These differences cannot establish a performance change.

Median software rendering took 2,483 µs for the companion, 652 µs for the
panel and 48 µs for the keycap. The shortest samples were 2.12 ms, 482 µs
and 44 µs respectively.

## December 24 comparison

The December 24 and 25 runs used a previous companion fixture.
Five release rounds rotated the three programs on one M5 Pro. Each added
an exclamation mark to a label and then removed it.
The table gives the median of five run statistics, with their ranges in brackets.

| Measure | Inuit `ac7dc8c1` | Rune `2e1b499` | GPUI 0.2.2 |
|---|---:|---:|---:|
| First submission, ms | 19.9 [18.1–20.4] | 20.1 [17.7–237.9] | 57.3 [51.3–65.7] |
| Unchanged submission, µs | 59 [56–63] | 283 [273–308] | 2,571 [2,459–2,745] |
| Edited submission, µs | 322 [310–358] | 395 [378–437] | 2,599 [2,570–2,762] |
| Edited submission p95, µs | 408 [376–609] | 469 [414–679] | 2,797 [2,667–2,941] |
| Edited process CPU, µs | 322 [310–358] | 395 [378–438] | 2,635 [2,609–2,824] |
| Edited GPU, µs | 109 [56–257] | 433 [124–433] | 317 [317–317] |
| Peak RSS, MiB | 31.5 [31.5–31.5] | 44.4 [44.3–44.8] | 62.5 [62.4–62.6] |
| Peak footprint, MiB | 102.3 [102.2–102.3] | 103.9 [103.8–104.3] | 123.1 [123.0–123.3] |

Inuit used 1.6 MiB less peak footprint than Rune. Their first submission,
edit p95 and GPU ranges overlapped. All 4,215 frames passed the sequence,
dimensions, draw count and GPU checks. GPUI drew in a window. Inuit and Rune
drew offscreen. Submission ends at Metal commit and excludes drawable wait.

## December 25 Inuit run

Across five runs of `39ebc398`, edited submission took 590 µs [490–669],
peak footprint reached 103.4 MiB [102.9–103.6] and peak RSS reached 32.7 MiB
[32.2–32.9]. The one-minute load average was 18.0 versus 7.2–7.8 on December 24.
The runs cannot separate code changes from machine load. All 1,405 frames
passed the same checks. The edit changed 102 pixels and reverting it restored
the original PNG byte for byte.

Median software rendering took 2,567 µs for the previous companion fixture,
580 µs for the panel and 46 µs for the keycap.

## Where the pictures differ

Separate captures with Inuit `20dae05` confirmed that all three drew the edit.
It changed 102 RGB pixels in Inuit, 121 in Rune and 108 in GPUI. Of 1,316,640
unedited pixels, 66,085 differed between Inuit and Rune and 91,528 between
Inuit and GPUI. Registering Geist weights 400, 500 and 600 separately in GPUI
reduced the latter count to 66,800. The timing table uses the variable font.
These results do not establish pixel parity.

## Repeat the 320-row trace

The [rows example](../../crates/inuit/examples/rows.rs) runs the Inuit side
on macOS with Metal, Geist and a 390 × 844 point viewport at 2×. Capture
separately because reading back pixels redraws the scene.

Both input flags work on any platform. The edited file inserts one `!` after
`Ridge map` in the second row (id 1) and preserves every other byte. The
previous edit also sorted the top-level JSON keys. Compare both files when
checking reference programs. The December 26, 28 and 30 SHA-256 hashes are:

- Original: `5213cb7f8d26eef80999b6d8fd65c9356007ee0fc53623db345795f967cb7997`
- Edited: `7ee25d4b97d61cd02cdf12a3fd4bb3b40bcda5873048c2123e731b3fd8e5e9d3`

```sh
INUIT_INAUGURATION=required cargo build --locked --release -p inuit --example rows
rows=${CARGO_TARGET_DIR:-target}/release/examples/rows
out=$(mktemp -d)
"$rows" --workload > "$out/rows.json"
"$rows" --edited-workload > "$out/rows-edited.json"
shasum -a 256 "$out/rows.json" "$out/rows-edited.json"
# macOS only:
"$rows" --capture "$out" > "$out/check"
cmp "$out/rows-140.png" "$out/rows-280.png"
/usr/bin/time -l "$rows" > "$out/frames" 2> "$out/memory"
```

Record both input hashes for each comparison.
Frame 0 includes host and Metal setup, excluding process launch and template
lowering. Compute the median and nearest-rank p95 separately for unchanged
frames 21–140 and alternating edits 161–280. The latter include 60 edits and
60 undos. The p95 is the 114th of 120 sorted times. Submission is wall time
to commit minus drawable wait, which is zero offscreen. For each edit,
subtract encoding time from submission to get `prepare_us` before taking
the median. For the whole process, divide the instructions retired from
`/usr/bin/time -l` by 1,000,000 and its peak memory values by 1,048,576 for MiB.

The instrumented reference programs are external. Set `WORKLOAD` to the
generated file and unset `CAPTURE` for timings. The offscreen comparison
used Rune `9f5126a8ce8e92dda7b061b36487900e30b3219a` on December 30 and
`076336d798f29f4258988f2a9bd72dbf4d6f8373` on December 28. Both used GPUI 0.3.0
(crate SHA-256 `92c8921628e3982138048a3f759d156040a440ca299c99977a8472e4c311035c`).
GPUI's headless window sets the scale to 2× directly. Rune records each
Metal commit and waits for all command buffers. For each frame, add the
wait to submission before taking the median time through completion.

The earlier windowed GPUI 0.2.2 runs used `GPUI_SCALE=2` and crate SHA-256
`979b45cfa6ec723b6f42330915a1b3769b930d02b2d505f9697f8ca602bee707`.
Those runs used Rune `034ff887aaed5ae1d26aac1a92f3ff9e0818a6c1` on December 28
and `2e1b499dfbc364ae6028f4c60e77cdf2c4dac4ac` on December 24. The revisions
alone do not reproduce the instrumentation.

### Checking the input correction on Linux

In 12 alternating release pairs on Linux x86-64, median process CPU per warm
update was 654 µs [632–704] with sorted keys and 662 µs [633–912] with the
one-byte edit. Peak process RSS was 14.96 MiB [14.77–15.23] and 15.03 MiB
[14.84–15.19]. These ranges overlap. A separate harness timed `set_data`
through entry to the `ScreenFrames` draw callback for frames 161–280. It
excluded drawing and submission. Separate software captures matched between
versions before, during and after the edit. The edit changed 102 pixels and
reverting it restored the original image.

## Replaying styled text

For 64 unchanged two-colour labels, headless replay reduced median time
including software paint from 1,947 to 1,095 µs in ten alternating M5 Pro
pairs (`ae9783d` and `2307513`). Forced misses took 1,909 and 1,908 µs.
Sharing repeated glyph and cell runs in `53c609e` reduced the extra live
allocation from 512,008 to 293,524 bytes. These measurements exclude windows
and guest rendering.

## Calling the field editor through the public ABI

Across eight alternating M5 Pro release pairs (`9b421ba` and `4aaec4b`),
Inauguration reduced median `inuit_edit` insertion from 76.2 to 55.8 ns
and backspace from 91.9 to 78.0 ns. Moving right rose from 58.5 to 66.6 ns.
These calls include validation and copying, excluding drawing. Reading fields
directly in `3969f2c` saved 432 bytes of guest code and 112 bytes of stack
in the manifest test. All 68,268 edits matched Rust.
