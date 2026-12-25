# Benchmarks of Inuit against GPUI and Rune

## Inuit on 2026-12-25

On the [320-row trace](#repeat-the-320-row-trace), `39ebc398` submitted edits
in 590 µs (490–669 across five release runs), up from 322 µs on December 24.
Peak footprint rose from 102.3 to 103.4 MiB (102.9–103.6), and peak RSS from
31.5 to 32.7 MiB (32.2–32.9). The one-minute load average was 18.0 versus
7.2–7.8 yesterday. These runs cannot isolate a code regression. Rune and GPUI
were not rerun. Submission excludes completion and display time.

All 1,405 frames had consecutive numbers, positive GPU times, the expected
record counts and 780 × 1688 pixels. The edit changed 102 pixels and reverting
restored the original PNG byte for byte. The separate [stage history](history.json)
added 29 samples. Median software renders took 2,567 µs for the companion,
580 µs for the panel and 46 µs for the keycap.

## Daily comparison, 2026-12-24

On the [320-row trace](#repeat-the-320-row-trace), Inuit submitted a changed
frame in **322 µs**, compared with 395 µs for Rune and 2,599 µs for GPUI.
Inuit used 1.6 MiB less peak memory than Rune. Their first submission,
edit p95 and GPU ranges overlapped. Submission excludes drawable wait and
does not measure time to display.

| Median [range] of five runs | Inuit `ac7dc8c1` | Rune `2e1b499` | GPUI 0.2.2 |
|---|---:|---:|---:|
| First submission, ms | 19.9 [18.1–20.4] | 20.1 [17.7–237.9] | 57.3 [51.3–65.7] |
| Unchanged submission, µs | 59 [56–63] | 283 [273–308] | 2,571 [2,459–2,745] |
| Edited submission, µs | 322 [310–358] | 395 [378–437] | 2,599 [2,570–2,762] |
| Edited submission p95, µs | 408 [376–609] | 469 [414–679] | 2,797 [2,667–2,941] |
| Edited process CPU, µs | 322 [310–358] | 395 [378–438] | 2,635 [2,609–2,824] |
| Edited GPU, µs | 109 [56–257] | 433 [124–433] | 317 [317–317] |
| Peak RSS, MiB | 31.5 [31.5–31.5] | 44.4 [44.3–44.8] | 62.5 [62.4–62.6] |
| Peak footprint, MiB | 102.3 [102.2–102.3] | 103.9 [103.8–104.3] | 123.1 [123.0–123.3] |

The M5 Pro ran all three programs in rotating order at load averages of
7.2–7.8. All 4,215 frames passed the size, sequence, draw count and GPU
checks. Inuit's edit changed 102 pixels and reverting restored the original
PNG exactly. GPUI presents in a window; the others render offscreen.
Text weights still differ. Inuit's edit median rose from 283 µs in the
earlier comparison, and Rune's rose from 335 µs. These separate runs do
not isolate a code regression.

The separate [stage history](history.json) tracks the [companion](companion.svg),
[panel](panel.svg) and [keycap](keycap.svg). Their charts show the shortest
sample, not the medians above. Run the release `bench` example with
`--write docs/benchmarks --revision "$(git rev-parse --short HEAD)"` to refresh them.

## Companion comparison, 2026-12-22

**One screen, three renderers, one Mac under load.** Machine load: load average
between 47 and 51 on 15 processors while the runs of the first table were made,
and between 65 and 174 while the runs of the second were made. The screen is
Atlas's companion screen, `examples/companion/CompanionScreen.inui` with its
context, in Geist, on a white page of 390 by 844 points at the scale 2, which is
780 by 1688 pixels. Each cell gives the shortest time and the median, in
microseconds unless it says milliseconds, over 120 frames in each of five runs,
or over the one first frame of each run. Every run was made with a release build
by Rust 1.99.1 on an Apple M5 Pro.

![Time of a frame of the companion screen in Inuit, GPUI and Rune](renderers.svg)

The chart shows Inuit at `070a27a` on 2026-12-22, and GPUI and Rune as
measured.

| Measure | Inuit | GPUI 0.2.2 | Rune |
| --- | ---: | ---: | ---: |
| A steady frame: the processor's time | 126 / 205 µs | 263 / 316 µs | 100 / 262 µs |
| A steady frame: the graphics processor's time | 166 / 167 µs | 53 / 244 µs | 331 / 334 µs |
| A frame after one row changed: the processor's time | 88 / 170 µs | 360 / 425 µs | 235 / 429 µs |
| A frame after one row changed: the graphics processor's time | 165 / 167 µs | 242 / 244 µs | 331 / 333 µs |
| The first frame: the processor's time | 29.3 / 36.8 ms | 96.7 / 99.8 ms | 38.9 / 41.5 ms |
| The first frame: the graphics processor's time | 477 / 478 µs | 583 / 585 µs | 1075 / 1082 µs |

Three things to read the table by:

- **GPUI's processor's time leaves out a wait.** Its renderer waits for a
  drawable of its window, which is waiting for the screen and not work. With
  that wait a steady frame of GPUI takes 294 / 354 µs.
- **Inuit's steady frame is made anew.** It is made with `Host::frame`, which
  reads the screen, lays it out and writes its records again. A screen that
  keeps its rows, `ScreenFrames`, is asked for a frame after it is given the
  same data again: that costs 65 / 131 µs. Only Inuit's program makes such a
  frame; Rune is asked for a steady frame the way a program asks Rune for one.
- **Some frames read a shorter time of the graphics processor.** Of GPUI's
  600 steady frames 16 read under 120 µs. The shortest was 53 µs and the
  median was 244 µs. We did not establish why those 16 readings were low.

Under a heavier load, with the load average between 164
and 174 for Inuit, between 65 and 79 for GPUI and between 65 and 89 for Rune,
five runs of each gave:

| Measure | Inuit | GPUI 0.2.2 | Rune |
| --- | ---: | ---: | ---: |
| A steady frame: the processor's time | 121 µs | 259 µs | 94 µs |
| A steady frame: the graphics processor's time | 166 µs | 240 µs | 331 µs |
| A frame after one row changed: the processor's time | 92 µs | 347 µs | 199 µs |
| A frame after one row changed: the graphics processor's time | 167 µs | 242 µs | 331 µs |
| The first frame: the processor's time | 38.2 ms | 82.8 ms | 34.0 ms |
| The first frame: the graphics processor's time | 478 µs | 583 µs | 1079 µs |

## Metal spends less time on ordinary draws

On `9364512` the companion's five cards and page alone took 159 µs on the
GPU, compared with 20 µs for the page alone. The general fragment shader
handles transforms, shadows, gradients and chains of rounded clips even
though this page uses none. Specializing that shader for root draws with
no effect table brought the cards and page to 132 µs. Layers and scenes
with a table still use the general shader.

The comparison below alternates two release builds of that revision, with
and without the specialization, on the same M5 Pro. The one-minute load
average was 9.0 to 9.6. Each cell gives the median and range of five run
medians in µs, 120 steady frames per run. Metal command buffer timestamps
exclude the CPU's work and the wait for completion.

| Screen | Records | GPU before | GPU after |
| --- | ---: | ---: | ---: |
| Companion | 253 | 185.4 (185.3–185.5) | 154.4 (154.3–154.5) |
| 20 rows | 377 | 314.8 (314.6–315.1) | 237.0 (236.4–237.1) |
| 80 rows | 377 | 314.7 (314.5–315.3) | 237.0 (236.4–237.1) |
| 320 rows | 377 | 317.9 (317.5–318.4) | 239.7 (239.6–240.2) |
| 600 characters | 693 | 217.2 (216.9–217.5) | 173.0 (172.8–173.4) |
| 6000 characters | 5006 | 246.9 (246.7–247.6) | 193.8 (193.7–194.3) |

After a row changed, the companion took 184.6 (184.5–185.0) µs on the GPU
before and 153.8 (153.7–154.0) µs after. All six screens produced identical
PNGs before and after, both steady and edited. The [Metal parity test](../../crates/inuit-gpu/tests/parity.rs)
also draws the same scenes with both shaders and compares every byte.

From ready data through the wait for Metal, the steady companion fell from
422 (415–438) to 387 (383–410) µs. First frames overlapped at 20.4 (18.9–22.6)
and 21.3 (18.1–23.3) ms. So did complete 320-row frames at 2.73 (2.53–2.94)
and 2.67 (2.52–2.91) ms. The processor still visits rows outside the viewport.
These runs isolate the shader change, not the differences between historical
revisions or machines under different loads.

## What moved since the last measurement, and why

The last measurement was made after three changes to Inuit, on a revision that
had none of the work of 2026-12-22 after it. The same programs of GPUI and
Rune were run again, so their smallest numbers moved only as the Mac did.

| Measure, at the shortest | Inuit then | Inuit now | GPUI then | GPUI now | Rune then | Rune now |
| --- | ---: | ---: | ---: | ---: | ---: | ---: |
| A steady frame: the processor's time | 96 µs | 126 µs | 244 µs | 263 µs | 96 µs | 100 µs |
| A frame after one row changed: the processor's time | 66 µs | 88 µs | 347 µs | 360 µs | 158 µs | 235 µs |
| The first frame: the processor's time | 38.9 ms | 29.3 ms | 81.6 ms | 96.7 ms | 30.9 ms | 38.9 ms |
| A steady frame: the graphics processor's time | 139 µs | 166 µs | 244 µs | 53 µs | 333 µs | 331 µs |

- **A steady frame of Inuit costs 30 µs more.** Four changes are in it. The
  layout now shapes the scripts of the world, which made a steady frame of the
  companion screen cost 322 µs on `b974f3e`, before the second wave below.
  The helpers of the layout run through the arithmetic that Inauguration wrote,
  since `4467461`: in Inuit's own benchmark the stage `layout` of the companion
  screen rose from 38 to 78 µs. The painters were rewritten in the same days to
  draw gradients, shadows, rounded clips and groups, and in the same benchmark
  `records` rose from 827 µs to 1.04 ms and `paint` from 451 to 614 µs. I have
  not divided that rise between the new parts and the arithmetic that runs
  through Inauguration. The second wave below brought the steady frame from
  322 µs to 126 µs.
- **The time of the graphics processor rose from 139 to 166 µs for Inuit.**
  The later controlled comparison above isolates the cost of the general
  shader on `9364512`. It cannot attribute the entire historical difference.
- **A frame after one row changed costs 22 µs more in Inuit.** That frame
  measures only the row that changed, so the second wave does not shorten it.
  The helpers of the layout and the painters are in it, as in a steady frame.
- **The first frame is 9.6 ms faster in Inuit.** The second wave is one of the
  changes of the day in it, and I have not separated it from the others.
- **Rune's frame after one row changed reads 77 µs more than before, and
  GPUI's 13 µs more.** Their programs did not change. Rune's shortest was 199 µs
  under the heavier load and 235 µs under the lighter one, where it was 158 µs
  a day before: the state of the Mac moves a shortest time by up to half.

## The second wave, in its own lines

The second wave keeps the shaping and the lines of each text in a host, lends
a node to the layout instead of copying it, and no longer places the children
of a stack while it only measures it. It is on `main` as `6867bfc` and
`070a27a`. Inuit alone was measured by its own harness with Metal, at the
shortest of 120 frames in each of three runs, or of five for the companion
screen: before the wave on `b974f3e`, with a load average of 16 to 18, and after
it on `070a27a`, with a load average of 47 for the companion screen and of 176
to 204 for the others.

| Screen | Before the wave | After the wave | What a frame lost |
| --- | ---: | ---: | ---: |
| The companion screen, a steady frame | 322 µs | 126 µs | 61 % |
| 20 rows | 985 µs | 319 µs | 68 % |
| 80 rows | 3.56 ms | 1.02 ms | 71 % |
| 320 rows | 15.6 ms | 3.63 ms | 77 % |
| A paragraph of 600 characters | 467 µs | 136 µs | 71 % |
| A paragraph of 6000 characters | 1.54 ms | 319 µs | 79 % |
| The first frame | 35.3 ms | 29.3 ms | 17 % |

The frames after the wave were taken under a heavier load than the frames
before it, so each gain is at least the one in the table. Measured twice on the
companion screen, at a load average of 50 and of 170, the shortest after the
wave was 126 and 121 µs: the shortest does not move with the load as the median
does.

Without the cache of texts, and on one revision so that nothing else differs,
the profiler of the comparison gives the same proportion: on `be2a34a` a whole
frame without Metal took 262 µs for the companion screen and 11.0 ms for 320
rows, and with the wave 70 µs and 3.2 ms, both at a load average of 21.

## What was measured and how

The revisions are Inuit `070a27a`, GPUI 0.2.2 from crates.io, which is the
version Atlas's `gpui = "0.2"` resolves to, and Rune
`2e1b499dfbc364ae6028f4c60e77cdf2c4dac4ac` of
`https://github.com/anomalyco/rune`.

**The measures.** A steady frame is the processor's time from the data of the
frame being ready to its command buffer being handed to Metal, after twenty
frames of the same data. A frame after one row changed follows a change of the
second row's label from “Ridge map” to “Ridge map!” or back. The first frame is
the first a program draws, which makes the pipelines and the glyph masks. The
graphics processor's time is read from the start and the end of the command
buffer of the frame, as Metal reports them.

**Inuit.** A program draws the screen with Inuit into a texture. A steady frame
is `Host::frame`, which reads the View IR with its context, lays the screen out
and writes the drawing records (`crates/inuit/src/lib.rs:951`), followed by
`Renderer::commit`, which gives the records to Metal
(`crates/inuit-gpu/src/metal.rs:269`). A frame after one row changed starts at
`ScreenHandle::set_data`, which is how a program hands Inuit new data, and goes
on with `ScreenFrames::frame` and the commit. The first frame starts before the
host and the renderer are made, so it includes reading the font, making the
pipeline and making every glyph mask of the screen.

**GPUI.** A program draws the screen with the elements of GPUI in a window of
390 by 844 points. The time starts in a callback GPUI runs at the start of a
frame of the window and ends when its Metal renderer has committed the command
buffer of that frame. In between GPUI builds the tree of elements again, lays
it out with Taffy, paints it into a scene, and the renderer writes the scene
into buffers for Metal and draws it.

**Rune.** A program draws the screen with the builders of Rune and its own
Metal backend into a texture that Rune makes. The time starts before
`Runtime::invalidate` and `Runtime::frame`, which build the tree of elements,
lay it out and make the drawing records, and ends when the command buffer of
the frame has been committed. Rune commits one command buffer for a frame.

**Two clocks.** A second number in each program's lines is the time by the
clock of the process: the time of the user and of the kernel, for every thread,
read at the same two moments with `CLOCK_PROCESS_CPUTIME_ID`. Waiting for a
drawable, for the graphics processor or for another program of the Mac does not
lengthen it. By that clock a steady frame is 127 / 200 µs for Inuit,
311 / 375 µs for GPUI and 102 / 258 µs for Rune.

**What was added to reach the command buffers.** GPUI 0.2.2 and Rune give a
program no way to reach the command buffer of a frame: Rune keeps its queue
private (`rune-gpu/src/metal/exports/surface.rs:31`) and the fields of a
command buffer private (`exports/command.rs:169`). Each was therefore built
from a copy with one addition that notes a command buffer when it is committed
and reads its start and end. GPUI's copy also lets a window report the scale 2:
the display of the Mac reports the scale 1, and without it GPUI drew 390 by 844
pixels where Inuit draws 780 by 1688.

## What each renderer does that the others do not

- **Inuit makes a steady frame anew.** It reads the View IR and the context
  again, lays the screen out again and writes the records again. A host keeps
  the glyph masks it has made, and since the second wave the shaping and the
  lines of each text.
- **A screen of Inuit that keeps its rows costs less.** Asked for a frame after
  nothing changed it takes 65 µs, and after one row changed 88 µs, against
  126 µs for a frame made anew.
- **Rune's steady frame costs less than half its changed frame: 100 µs against
  235 µs.** The default features of Rune include `retained-paint`, which reuses
  the paint of a frame whose elements did not change.
- **GPUI draws the whole screen again after a change.** In this measurement a
  change in one row made it build, lay out and draw the whole screen, so a
  frame after one row changed costs it more than a steady frame. It keeps the
  shaped lines of text from one frame to the next.
- **The time of the graphics processor does not fall after a change for any of
  the three.** It is 165 µs for a changed frame of Inuit as for a steady one,
  about 242 µs for GPUI and about 331 µs for Rune.

## The same screen made heavier

The screen was made heavier in two ways: with 20, 80 and 320 rows in place of
five, and with a paragraph of about 600 and 6000 characters in place of one
line. The rows run past the bottom of the page. Each number is the shortest
processor's time of a steady frame in microseconds, then the shortest time of
the graphics processor.

| Workload | Inuit | GPUI 0.2.2 | Rune |
| --- | ---: | ---: | ---: |
| 5 rows | 126, 166 | 263, 53 | 100, 331 |
| 20 rows | 319, 271 | 495, 314 | 160, 429 |
| 80 rows | 1024, 271 | 1198, 314 | 280, 428 |
| 320 rows | 3632, 274 | 4306, 314 | 617, 429 |
| A paragraph of 600 characters | 136, 191 | 353, 58 | 177, 330 |
| A paragraph of 6000 characters | 319, 218 | 438, 88 | 285, 333 |

The load average was between 176 and 204 for Inuit, between 202 and 230 for
GPUI and between 208 and 224 for Rune. GPUI's median GPU time was 278 µs on
both paragraphs, well above its shortest readings of 58 and 88 µs.

- **All three leave out what lies beyond the screen.** Their time on the
  graphics processor barely moves from 20 rows to 320. Inuit writes the same 377
  records for 20, 80 and 320 rows, GPUI the same 363 glyphs and Rune the same
  377 records.
- **A row still costs Inuit far more than it costs Rune.** From 20 to 320 rows a
  frame costs 11.0 µs more per row in Inuit, 12.7 in GPUI and 1.5 in Rune. Before
  the second wave a row cost Inuit 49 µs. Inuit still reads and lays out every
  row. This comparison does not separate that work from the cost of calling
  the layout helpers through Inauguration.
- **The gap on long paragraphs narrowed.** A paragraph of
  6000 characters takes 319 µs in Inuit and 285 in Rune, where it took 498 µs
  in Inuit and 223 in Rune before the second wave. Inuit measures every text of
  a frame twice, once at the width of its column and once at its own width, and
  since the second wave the second measurement copies the lines of the first.
- **A list of 320 rows needs more than four megabytes of working memory.** A
  host has four megabytes, and its frames then fail with an error that says how
  many bytes it needed. `Host::with_room` makes one with more, and these
  numbers were taken with one of sixteen.

## A gradient, a shadow and a rounded clip

The new parts of Inuit were measured beside a plain record, and the shadow and
the rounded clip beside Rune, which draws both. Four screens of Inuit hold
small boxes with rounded corners on a white page of 220 by 220 points, plain,
with a gradient from one corner to the other, with a shadow of 6 points down
and a blur of 15, and with a child cut off at their rounded corners. Three
screens of Rune hold the same boxes, the same shadow and the same cut. Each was
drawn with 5 boxes and with 20, and the time of one record is the slope between
the two, at the shortest of 300 frames for Inuit and of 100 for Rune. The load
average was between 171 and 195.

| Per record | Inuit: making the records | Inuit: software | Inuit: graphics processor | Rune: the processor | Rune: graphics processor |
| --- | ---: | ---: | ---: | ---: | ---: |
| A plain box | 1.84 µs | 9.47 µs | 1.03 µs | 0.73 µs | 0.93 µs |
| A gradient | 2.48 µs | 19.1 µs | 1.27 µs | | |
| A shadow | 2.41 µs | 185 µs | 4.05 µs | 5.2 µs | 16.4 µs |
| A rounded clip | 3.32 µs | 13.5 µs | 1.19 µs | 3.1 µs | 2.5 µs |

- **The graphics processor pays less for a shadow in Inuit than in Rune: 4.1 µs
  against 16.4 for each record.** For a rounded clip it pays 1.2 µs against 2.5.
- **A shadow costs the software path of Inuit 175 µs for each record.** The
  blur of a shadow is the most expensive thing the painter of the processor
  draws. A gradient costs it 9.6 µs more than a plain box and a rounded clip 4.0.
- **Making the records is not compared.** Inuit's column is the time of
  `Host::frame`, which reads, lays out and writes the records of a screen; Rune
  has no such stage apart from the rest of its frame, so its column is the
  whole of a frame: building, laying out, painting and encoding.
- **Rune draws no gradient in this measurement, and GPUI is not in it.** The
  program of GPUI draws in a window, and no screen of it with these parts was
  written.

## How the pictures differ

The three pictures of the screen have the same geometry to within one point.
Inuit's five rows start at 131.5, 193.5, 255.5, 318 and 380 points from the top,
and GPUI's and Rune's at 131.5, 193.5, 255.5, 317.5 and 379.5. The white of
the page and the grey of the rows are the same.

- **GPUI draws every line at the regular weight of Geist.** Inuit and Rune draw
  the title and two headings at the weight 600 and the labels of the rows at
  500. GPUI 0.2.2 chooses one face for a family by weight
  (`src/platform/mac/text_system.rs:140`), and `Geist[wght].ttf` is one face, so
  the weight axis of the font is never set.
- **Inuit's running text is lighter.** For the subtitle, which all three draw at
  the regular weight, the ink summed over the line is 14 % less in Inuit's
  picture than in GPUI's or Rune's. For the title Rune has 12 % more ink than
  Inuit, and GPUI, at the regular weight, 16 % less.
- Between 1.3 % and 2.3 % of the pixels differ by more than 32 in one channel
  between any two of the pictures.

## What was not measured

- The original trace supplied GPUI with one variable face. The [separate
  weight control](#static-geist-faces-narrowed-the-gpui-pixel-gap) measures
  the effect of supplying the three requested weights.
- A frame of GPUI that is not paced by the screen. Its renderer waits for a
  drawable on some frames, and that wait is left out of its processor's time.
- The time the graphics processor spent on the pipelines of Rune before the
  first command buffer of its first frame.
- A frame asked for after nothing changed, through a screen that keeps its
  rows, for GPUI and Rune.
- A gradient in Rune, and any of the three parts in GPUI.
- Why the time of the graphics processor rose from 139 to 166 µs for Inuit
  since the last measurement.

## How to repeat it

Run `cargo run --release -p inuit --example bench` to measure each stage of
a frame. The [benchmark](../../crates/inuit/examples/bench.rs) rejects failed
guest renders and empty draw lists before reporting timings.

The [320-row trace](#repeat-the-320-row-trace) includes Inuit's program and the
shared input. The two reference programs are external. Each prints the time by the clock of the
wall from the data being ready to the command buffer being committed; the time
by the clock of the process; the graphics processor's time read from that
buffer; and the number of drawing records. Inuit's program uses the crates of
Inuit as they are. GPUI's program uses the elements of GPUI in a window whose
time is read through the copy described above. Rune's program uses the builders
of Rune and the copy that reads its command buffers. A fourth and a fifth
program draw the boxes of the gradient, the shadow and the rounded clip, one
with Inuit and one with Rune.

## One label in 320 rows

The direct binding change
skips lowering the entire tree when one nonempty, unescaped text value changes.
It updates the offsets of later strings and keeps unaffected controls. A change
that could affect structure, an action or an explicit label takes the full path.
The host still submits a frame. At this step Rune still handled the edit faster.

| Median per run, then median [range] of five runs | Inuit `ff52d50` | Inuit `aa36e41` | GPUI 0.2.2 | Rune |
|---|---:|---:|---:|---:|
| Unchanged submission, µs | 46 [45–49] | 46 [46–48] | 2,761 [2,448–4,104] | 242 [240–257] |
| Edited submission, µs | 1,501 [1,484–1,515] | 737 [735–754] | 3,179 [2,655–3,699] | 318 [316–327] |
| Edited process CPU, µs | 1,500 [1,484–1,514] | 737 [735–751] | 3,299 [2,686–3,804] | 319 [317–328] |
| Edited GPU, µs | 127 [120–237] | 92 [82–237] | 318 [317–319] | 92 [92–430] |
| Peak resident memory, MiB | 33.1 [32.8–33.3] | 31.5 [31.3–31.5] | 62.9 [62.8–63.1] | 44.9 [44.8–44.9] |
| Peak footprint, MiB | 103.8 [103.5–104.0] | 102.3 [102.1–102.4] | 123.7 [123.5–123.8] | 104.4 [104.3–104.4] |

On the M5 Pro, five rounds rotated the four release programs under load
averages of 5.1 to 7.6. Both Inuit builds required Inauguration `60f62d6d`.
Each run submitted 281 frames at 780 × 1688. Frames 21–140 kept the same
data. Frames 161–280 alternated “Ridge map” and “Ridge map!” in row two.
The drawing count changed by one on every edit. Submission excludes drawable
wait and ends at commit, before the display shows the frame. Inuit receives
the whole data document; the other programs mutate local state. The workloads
and text rendering differ, and the GPU ranges overlap. These measurements
do not establish overall renderer parity.

`/usr/bin/time -l` reports peak footprint separately from resident memory.
In five additional rounds on `ff52d50`, one host without screenshots used
103.56 MiB [103.52–104.05]. Adding just the two extra draws, readbacks and
PNG captures raised it to 185.20 MiB [185.11–185.55]. Keeping a second host
instead raised it to 109.72 MiB [109.55–110.44]. The table uses one host
without captures. Separate checks compared the original and edited PNGs.

### Reuse empty rows and repeated clips

On the same M5 Pro, sharing the last clip intersection within each scene pass
and checking vertical bounds first cut median edit submission from 742 µs
[730–832] to 330 µs [320–337]. Reusing unchanged empty draw runs and comparing
binding bytes a word at a time brought it to **240 µs**. The cache keeps runs
before occlusion so removing a cover still reveals the content underneath.

| Median [range] across five runs | Inuit after both changes | GPUI 0.2.2 | Rune |
|---|---:|---:|---:|
| Unchanged submission, µs | 47 [46–55] | 2,545 [2,461–4,703] | 248 [233–265] |
| Edited submission, µs | 240 [236–241] | 2,618 [2,575–3,011] | 315 [312–330] |
| Edited submission p95, µs | 293 [278–333] | 5,466 [5,401–5,848] | 395 [370–431] |
| Edited process CPU, µs | 240 [237–241] | 2,577 [2,541–2,985] | 315 [312–330] |
| Edited GPU, µs | 51 [51–52] | 318 [318–318] | 92 [90–92] |
| Peak resident memory, MiB | 31.3 [31.3–31.7] | 62.9 [62.9–63.0] | 44.9 [44.8–45.0] |
| Peak footprint, MiB | 102.0 [102.0–102.4] | 123.6 [123.6–123.7] | 104.3 [104.3–104.9] |

Five rounds rotated all five programs, including the two intermediate Inuit
builds. Load averages ranged from 5.9 to 8.2. All 7,025 frames had the expected
dimensions and draw counts, including one extra draw on each longer label.
The Inuit builds produced identical PNGs at frames 140 and 279. The other
renderers use different text and draw primitives. These results cover one
label edit, not scrolling, cold launch or time to display.

### Reader identity during a label edit

Rebuilding every row identity on each edit raised median submission from
243 to 568 µs in ten alternating pairs on the M5 Pro. The revised host keeps
row identities when an edit preserves keys and checks the affected names.
It still resolves keys again when the displayed value is itself an item key.

In ten new pairs against `b49ab93`, the revised candidate took 241 µs
[237–560] versus 240 [234–271]. Median run p95 was 311 versus 281 µs, and
peak footprint was 102.59 versus 102.01 MiB. All 5,620 frame sizes and draw
counts matched. These samples cover frames 161–280 with PNG capture disabled,
before the additional negative-index guard. The large slowdown disappeared;
the spread does not establish equal tail latency.

## Reusing shaping for single-line fields

On Linux, editing one of 16 ASCII fields took 141 µs per frame instead of
420 µs when the insertion map reused the layout's shaped runs. Each frame
still built the insertion map. Shaping a single `office AV sample` and
building its stops took 8.52 µs in isolation, versus 1.21 µs for stops alone.
These are release Rust fallback measurements of `ScreenFrames::show`, not
GPU submission, display time or a comparison with another renderer.

| Fields and input | Before, µs | After, µs |
| --- | ---: | ---: |
| 1 unchanged | 16.47 [16.22–16.72] | 7.82 [7.71–9.23] |
| 1 edited | 39.44 [37.49–40.09] | 20.89 [20.79–23.49] |
| 16 unchanged | 194.06 [154.56–205.00] | 66.50 [66.19–70.90] |
| 1 edited, 15 unchanged | 420.18 [395.51–458.14] | 141.00 [135.58–151.85] |

Each cell gives the median and range of seven alternating run averages on
one pinned CPU. Start from `c2a184d` and change only `crates/inuit/src/lib.rs`
to its version at `6943a8f`. Stack `input #q0 bind=q0 w-96 h-10 text-[16px]`
with consecutive indices, using Geist Regular and `office AV sample` followed
by the index. Show at 480 × 800, scale 1. Alternate typing `x` and Backspace
in the first field, or pass no input. After 64 warmups, time 4,000 frames
for one field or 600 for 16, checking the field text and counting draws.

Separate software renders matched all pixels and 1,127,424 insertion stops
over 1,024 alternating edits and 1,024 consecutive appends. In five fresh
processes per build, peak requested heap stayed at 7,265,831 bytes for
alternating edits and went from 15,538,819 to 15,503,073 bytes for appends.
Peak resident memory ranges overlapped in both workloads.

## Cold layout of printable ASCII

For a 6,000-character subtitle, passing one left-to-right run to HarfRust
reduced the median time inside a fresh `Host::frame` by 26%. The ordinary
Companion and the 320-row variant showed no clear frame-time change.
These measurements exclude host creation, display and GPU submission.

| Long subtitle, µs | Before | After |
| --- | ---: | ---: |
| Text layout alone | 2,079 [2,052–2,233] | 1,300 [1,259–1,638] |
| Fresh `Host::frame` | 3,399 [3,190–3,928] | 2,507 [2,413–2,686] |

Start with `474c699` and change only `crates/inuit-text/src/shaping.rs` to
its version at `2f35555`. Use the Companion fixture at 390 × 844 points,
scale 2, with `Geist[wght].ttf` at weight 400. Repeat `Choose what Atlas
should do next. ` including the final space and take the first 6,000 bytes
as `subtitle`. In each Linux release run, discard three warmups. Time
`layout_styled` on all nonempty texts at width 780 for 32 samples and
`Host::frame` on a new host for 12 samples. The table gives the median and
range of the middle samples (upper middle) from nine alternating run pairs.

Layout requested 1,359,628 bytes instead of 1,810,663, counting each
allocation and the full new size of each reallocation. Peak resident memory
ranges overlapped. The layout, draw records and software pixels matched on
all eight inputs, including the keycap, panel and two subtitle lengths.

## Software radial fills took half the CPU time

Using `libm::sqrtf` in place of the approximate root and a second refinement
halved the time to clear and paint a 256 × 256 opaque radial fill. Release
code used `fsqrt` on the Mac and `sqrtss` on Linux. The linear control and
the radial fills produced identical bytes before and after. In the separate
eight-layer border test, only pixel (36, 4) changed, matching Mesa Vulkan.

| CPU µs per frame, median [range] | Before | After |
| --- | ---: | ---: |
| Mac arm64, radial | 211 [209–245] | 103 [102–108] |
| Mac arm64, linear | 82 [81–85] | 82 [81–88] |
| Linux x86-64, radial | 1,206 [1,173–1,283] | 605 [600–642] |
| Linux x86-64, linear | 478 [475–516] | 484 [471–525] |

Compare the rounded-border fix with `9dbc9b4` on Mac and `71de9e3` on Linux.
Use `inuit_soft::paint` with its default desktop edge path. Set rectangle and
clip to `[0, 0, 256, 256]`, with one `EFFECT` draw and one gradient slot.
Use colours `0xff4080ff` and `0x1242ffff`, centre (128, 128) and radius 182,
or a line from (0, 0) to (256, 256). Clear the buffer to zero each frame.
After ten warmups, divide thread CPU time for 120 frames by 120. Alternate
the order of the two binaries over eleven pairs, checking the output outside
the timed loop. This excludes layout, submission and display.

## Repeat the 320-row trace

The [rows example](../../crates/inuit/examples/rows.rs) reproduces the Inuit
side without the separate comparison checkout. It uses the companion template,
Geist variable font, one host and a 390 × 844 point viewport at 2×. Generate
the context on any desktop. Timing requires macOS and Metal.

```sh
INUIT_INAUGURATION=required cargo build --locked --release -p inuit --example rows
rows=${CARGO_TARGET_DIR:-target}/release/examples/rows
out=$(mktemp -d)
"$rows" --workload > "$out/rows.json"
shasum -a 256 "$out/rows.json"
"$rows" --capture "$out" > "$out/check"
cmp "$out/rows-140.png" "$out/rows-280.png"
/usr/bin/time -l "$rows" > "$out/frames" 2> "$out/memory"
```

The input is 18,499 bytes, SHA-256
`7d0e3470c1e449a5d43c7cd8578e35cbf901b78c03cf9441cb4e0bf792e3fdbf`.
Run captures separately: they redraw the measured scene after completion.
In the `20dae05` renderer, frame 279 added an exclamation point to “Ridge map”
and changed 102 pixels at x 252–257, y 428–452. Frame 280 restored the exact
PNG. The old Inuit capture differs at 40 rounded-edge pixels in both states.

After the `lower` line, each row gives the frame number, wall time to commit,
process CPU, GPU duration, completion wait, drawable wait (zero offscreen),
encoding through commit, pixel width, pixel height and record count. Times
are in microseconds. Frame 0 includes host and Metal setup but excludes template
lowering and process launch. Frames 21–140 reuse `Host::frame`. Frames 161–280
include `set_data` and `ScreenFrames::frame`, alternating the longer label on
odd frames and the original on even frames. The program rejects failed commands,
missing frames and edits that do not add exactly one record.

### Revision `20dae05` submitted edits in 283 µs

Five release rounds on the M5 Pro rotated Inuit, Rune and GPUI, starting one
position later each round. Load averages ranged from 8.3 to 10.3. All 4,215
frames had consecutive numbers, positive GPU times, 780 × 1688 pixels and the
expected count changes. The baseline counts were 376 records, 377 instances
and 363 glyphs respectively. Subtract drawable wait from wall time. Take the
median and nearest-rank p95 of each 120-frame window, then the median and
range of each statistic across runs. Memory comes from `/usr/bin/time -l`.

| Median [range] | Inuit `20dae05` | Rune `2e1b499` | GPUI 0.2.2 |
|---|---:|---:|---:|
| First submission, ms | 17.2 [16.0–20.2] | 17.6 [16.8–23.9] | 43.4 [42.6–45.6] |
| Unchanged submission, µs | 46 [45–47] | 245 [231–257] | 2,567 [2,422–3,909] |
| Edited submission, µs | 283 [280–297] | 335 [316–341] | 2,656 [2,387–4,084] |
| Edited submission p95, µs | 370 [313–421] | 395 [393–463] | 5,318 [2,762–5,509] |
| Edited process CPU, µs | 283 [280–296] | 335 [316–341] | 2,616 [2,409–4,092] |
| Edited GPU, µs | 257 [56–257] | 166 [92–432] | 318 [317–318] |
| Peak RSS, MiB | 32.2 [32.0–32.3] | 44.9 [44.9–45.1] | 62.9 [62.8–63.0] |
| Peak footprint, MiB | 102.9 [102.7–102.9] | 104.4 [104.4–104.6] | 123.6 [123.5–123.7] |

The reference programs ran with `WORKLOAD` set to the generated file,
`GPUI_SCALE=2` and `CAPTURE` unset. GPUI uses the crates.io archive with
SHA-256 `979b45cfa6ec723b6f42330915a1b3769b930d02b2d505f9697f8ca602bee707`.
Its published tree was dirty, so the Git revision alone cannot reproduce it.
Rune uses the commit above with the workspace narrowed to `crates/rune` and
command-buffer instrumentation. Neither reference is a dependency of Inuit.

Inuit had lower median submission time and peak memory on this trace. Its
edit p95, GPU time and first submission overlap Rune's ranges. GPUI uses a
window, the others render offscreen, and text weights differ. These results
do not measure display latency or establish equal output quality.

Separate captures confirm that all three drew the edit. Adding `!` changed
102 RGB pixels in Inuit, 121 in Rune and 108 in GPUI, all within y = 428–452
(frame 279 for Inuit and Rune, 281 for GPUI). Removing it on frame 280
restored the original PNG byte for byte in Inuit and Rune. Comparing the
unedited images at identical coordinates, 66,085 of 1,316,640 pixels differed
between Inuit and Rune and 91,528 between Inuit and GPUI. Compare exact RGB
values, ignoring alpha, from `sips` BMP conversions of the Inuit and Rune
PNGs and the raw GPUI BGRA capture.

### Static Geist faces narrowed the GPUI pixel gap

The same GPUI build reproduced its original baseline byte for byte. In a
second executable, only the registered fonts changed. Generate three faces
from the same Geist file, then pass all three to `add_fonts` in weight order
instead of the variable file. Keep the family `Geist` and the existing 400,
500 and 600 requests. This is a reference control, not a change to Inuit.

```sh
for w in 400 500 600; do
  fonttools varLib.instancer --update-name-table --no-recalc-timestamp \
    'examples/fonts/Geist[wght].ttf' wght=$w -o "$w.ttf"
done
```

| Unedited 780 × 1688 frame compared with Inuit | GPUI variable | GPUI static | Rune |
|---|---:|---:|---:|
| Pixels with any RGB difference | 91,528 | 66,800 | 66,085 |
| Pixels with a channel difference over 32 | 59,909 | 31,802 | 29,664 |

The regular subtitle had the same ink in both GPUI captures. The medium
“Ridge map” label moved from 313,518 to 367,099, close to Rune’s 367,445.
Inuit measured 323,723. Sum the positive difference between the background
and the red channel over x = 72–499, y = 411–473 for the label, and x =
40–499, y = 106–155 for the subtitle. Equal requested weights still leave
differences in rasterization and placement.

Six pairs of GPUI runs alternated which executable ran first, without
capture. All 3,372 frames passed the size, sequence, GPU and glyph-count
checks above. Median edit submission was 2,987 µs (2,949–3,023) with one
face and 3,018 µs (2,858–3,080) with three. Peak footprint was 123.32 MiB
(123.20–123.34) and 123.46 MiB (123.20–123.69). Both ranges overlap.
These paired runs isolate font registration and do not replace the
three-engine timing rounds.

### Top-aligning the tags removed a reference mismatch

The GPUI trace centred the 14-point tag beside its 17-point label. Inuit's
[companion](../../examples/companion/CompanionScreen.inui) uses `hstack`
without an alignment class, which [defaults to start](../../crates/inuit-crepus/src/inuit.rs).
Switching only the GPUI row from `items_center()` to `items_start()` with
the three static faces changed 13,849 pixels, all in the tag columns
(x = 529–707). The centred control reproduced the previous baseline exactly.

| Pixels with a channel difference over 32 | GPUI centred | GPUI start | Rune |
|---|---:|---:|---:|
| Original Inuit frame | 31,802 | 26,323 | 29,664 |
| Edited label | 31,859 | 26,380 | 29,735 |
| Original frame, square-root coverage probe | 29,543 | 23,609 | 23,498 |

The last row is a separate Metal experiment. Before drawing, replace each
glyph mask byte `a` with `round(255 * sqrt(a / 255))` and invalidate the
page marks. Leave the positions, colours and fills alone. The “Ridge map”
ink sum rose from 323,723 to 357,911. Moving all glyphs up or down one
device pixel instead made the Rune count worse (34,648 or 43,935). The
restored frame matched the original for each variant. One light screen
cannot establish a better default for other fonts or backgrounds. Inuit
still uses the original coverage.

Six alternating GPUI pairs without capture passed all 3,372 frame checks.
Median edit submission was 4,115 µs (3,198–6,426) centred and 3,710 µs
(2,977–5,398) top-aligned. Peak footprint was 124.02 MiB (123.63–124.91)
and 123.70 MiB (123.50–123.92). The ranges overlap. Use start alignment
for future comparisons and keep the earlier timings labelled as centred.

### A wider font exposed a missing spacer in the GPUI trace

With Geist Mono, the GPUI label touched the tag where Inuit wrapped the
label. The companion row has a growing spacer with a 12-point gap on each
side. `justify_between()` alone reserves neither gap. In the top-aligned
GPUI trace, use `gap(px(12.))`, put `div().flex_grow()` between the two
children, allow the label to wrap with `min_w(px(0.)).whitespace_normal()`
and keep the tag at `flex_shrink_0()`. Both Geist Sans captures stayed
byte-identical to the top-aligned control. The wider face changed the
comparison enough to reverse the result of the coverage experiment.

| Geist Mono pixels with a channel difference over 32 | Original | Edited |
|---|---:|---:|
| Space between, linear coverage | 81,378 | 81,438 |
| Space between, square-root probe | 82,049 | 82,110 |
| Explicit spacer, linear coverage | 26,592 | 26,652 |
| Explicit spacer, square-root probe | 23,127 | 23,188 |

Repeat the 2× capture with `examples/fonts/GeistMono[wght].ttf` in Inuit
and static instances at 400, 500 and 600 in GPUI. Compare the maximum
absolute RGB channel difference per pixel at 780 × 1,688. Restoring the
label reproduced the original Inuit buffer for both coverage variants.
These captures measure agreement with GPUI, not readability or speed.

## Glyph scans retained only the mask bytes for 282 outlines

On the M5 Pro, `rasterize` used 119,492 arena bytes instead of 265,263 at
`3506fba`. All 119,492 output bytes matched. This counts the mask pass only:
the new code also reserves 336 bytes of local arrays per call, reused across
rows. The figures exclude outline storage, shaping and atlas packing.

To repeat, build `inuit-text` in release without optional features. Prepare
the outlines of ASCII `!` through `~` in Geist variable at weight 400 for
24, 34 and 48 pixels per em in that order. Rasterize the whole set into one
fresh 4 MiB arena per pass, then read `Scratch::used`. Compare concatenated
mask bytes outside timing. Alternate which build runs first over ten pairs.
Discard four warmups per process and take the median of 30 passes. Median
times across processes overlapped: 2.096 ms (2.037–2.169) before and 2.080 ms
(2.041–2.172) after. This establishes a scratch saving, not a speedup.

The Linux flat guest and QEMU drew “Hello, Inuit!” in Geist Regular at
13 pt and the overlapping-contour control at 80 × 60 pt, 4×. All 153,600
pixels matched the host. Full-frame scratch fell from 45,278 to 41,367 bytes
for the text and from 105,092 to 105,064 for the control. One byte short
returned the required size without changing the guards. The maximum stack
use observed on these two fixtures stayed at 31,824 of 65,536 bytes. The
flat binary grew by 848 bytes in the paired build.

### Selecting edges once per row

On the same 282-outline workload, the M5 Pro took 2.705 ms (2.329–2.969)
at `cad56b9` and 1.771 ms (1.578–2.258) when the four scans shared a list
of candidate edges. These are medians of 12 alternating release pairs,
using the same warmup and sampling procedure above. Every pair matched
all 119,492 mask bytes and used 119,492 arena bytes. The new local list
costs 256 bytes per call. This measures rasterization of prepared outlines,
not the cost of drawing a screen with cached glyphs.

On Linux, nine tall bars before or after 128 short boxes took 13% and 49%
less time respectively across 12 alternating pairs. Splitting the bars
around the boxes (one before, eight after) took 127.613 ms before and
129.022 ms after, slower in seven pairs. In that order the first candidate
is early but the seventeenth is late, so almost the whole outline gets
scanned again. All 5,939,458 mask bytes matched. The x86-64 guest reserved
272 more stack bytes in `rasterize`, but the peak across five QEMU frames
stayed at 32,896 bytes. Code grew by 448 bytes inside existing padding;
the flat image stayed at 1,077,248 bytes and fixups grew by 32 bytes.

## Packing Vulkan pages on the CPU

On the M5 Pro, packing a mask and four pictures took 2,975 µs (2,747–3,384)
at `4dc1308` and 65 µs (62–78) with one reservation and fixed-width word
copies. The host vector held the same 1,114,137 words. Its capacity fell
from 1,441,792 to 1,114,137 words, saving 1,310,620 bytes of reserved space.
This measures neither resident memory nor GPU upload or display time.

The release probe alternated order over six pairs. Each sample times
`drop(black_box(pack(black_box(&source), output, u32::MAX).unwrap()))`
in `inuit-gpu` with `vulkan` enabled. The numbers above are the median and
range of six run medians, 101 samples per run. Use identity 640 × 480 output,
no records or marks, one 511 × 513 mask and zero, one, then four 512 × 512
RGBA pictures. All pages borrow the same warm 1 MiB buffer with byte `i % 251`
at index `i`. Check the wrapping sum of the packed words outside the timer:
3,642,988,415, 79,075,585 and 2,273,811,883 respectively. The shared input
favours cache reuse. The mask padding test checks each final word separately.

## Replaying styled text

An identical headless frame with 64 two-colour labels now reuses the last
scene. On the M5 Pro, the median including software paint fell from 1,947
to 1,095 µs. The host retained 512,008 more bytes. This is a tradeoff for
repeated `Host::frame` calls, not a change to live windows or the guest.

| Label | Before, µs | Replay, µs | Additional live bytes |
| --- | ---: | ---: | ---: |
| Two visible spans | 1,947 [1,876–2,347] | 1,095 [1,050–1,104] | 512,008 |
| First span transparent | 1,425 [1,398–1,537] | 647 [641–682] | 409,608 |
| Plain text | 1,082 [1,057–1,262] | 1,076 [1,053–1,119] | 0 |
| First span a link | 1,963 [1,895–2,069] | 1,903 [1,866–2,095] | 0 |

Compare `ae9783d` with `2307513`. Alternate order for ten release
pairs, with 20 warmups and 100 timed frames per label and build. The table
gives the median and range of run medians. Count live Rust allocation bytes
after dropping the final frame and pixels, relative to the newly constructed
host. This excludes allocator overhead and does not measure peak footprint.

Use Geist Regular, 620 × 1600 at 1×, context `{}`, and 64 root text nodes
with literal parts `abcdefghijklmnopqrstuvwxy` in `#445566ff` and
`ABCDEFGHIJKLMNOPQRSTUVWXYZ` in `#334455ff`. Change the first alpha to zero,
join the literals into plain content, or give the first part `link: one`
and `onClick: /one` for the other cases. Each frame produced 3,265 records
or 1,665 with hidden ink. Each pair's final BGRA buffers matched. Alternating
`{}` and `{ }` forced misses: over eight pairs the two-colour median including
software paint was 1,909 µs before and 1,908 µs after, with overlapping ranges.

Sharing identical glyph and cell runs reduced the two-colour snapshot's
extra live bytes from 512,008 to 293,524 and the partially transparent
snapshot's from 409,608 to 191,124. Plain labels saved 38,556 bytes. The
linked control still bypassed replay. In ten alternating pairs against
`2307513`, two-colour replay including paint took 1,078 [1,049–1,212] µs
before and 1,136 [1,072–1,183] µs after. Forced misses took 1,910
[1,871–2,072] and 1,921 [1,875–2,071] µs. Neither shows a clear time win.

## Calling the field editor through the public ABI

On the M5 Pro the linked Inauguration entry reduced insertion and
backspace time. The movement results were mixed. These are nanoseconds
per `inuit_edit` call, including validation and copying, without drawing.
Ranges show the lowest and highest run medians across eight alternating
release pairs. The baseline `9b421ba` used Rust for dispatch and already
linked the Inauguration splice helper.

| Operation (caret, anchor in bytes) | Before | Linked entry |
|---|---:|---:|
| Insert (6, 6) | 76.2 [72.0–107.9] | 55.8 [51.9–58.5] |
| Replace (13, 5) | 63.4 [60.6–90.1] | 57.6 [54.0–64.4] |
| Backspace (24, 24) | 91.9 [88.1–134.9] | 78.0 [74.2–81.6] |
| Right (13, 13) | 58.5 [55.0–83.7] | 66.6 [63.4–70.4] |
| Shift-left (24, 5) | 63.6 [60.1–87.7] | 72.0 [66.1–73.9] |
| Start (8, 8) | 26.5 [24.8–34.2] | 23.3 [21.1–24.1] |
| Select all (7, 12) | 16.9 [15.8–22.1] | 23.5 [21.8–24.3] |

Build `inuit-abi` and `inuit-inaug` in release mode with `rust-way` enabled
and its default `Built` selection. Use `Find e\u{301} and 👩‍💻 now` in Rust
string syntax, insert `z`, and reuse a 64-byte output buffer. Set `extend`
only for Shift-left. Alternate the public entry and the direct binding in
batches of 50,000 identical requests, passing pointers through `black_box`.
Discard the first pair and take the median of the next twelve. Compare the
report and output after each batch. The direct binding alone reduced
select-all from 45.3 to 22.6 ns, still slower than the old public path.

Reading individual request fields instead of unpacking pairs reduced the
x86_64 guest's code by 432 bytes relative to `4aaec4b`. The relocated
manifest test used 1,424 instead of 1,536 stack bytes including the harness.
The flat image stayed at 1,097,728 bytes. All 68,268 edits matched Rust.
On the M5 Pro, twelve alternating release pairs using the procedure above
gave overlapping ranges: backspace took 70.65 [68.85–73.59] versus 68.55
[65.54–71.26] ns and select-all took 20.66 [19.59–22.22] versus 19.87
[19.39–21.08] ns. The smaller entry saves guest memory; these timings
do not establish a general movement speedup.

### An ASCII shortcut slowed Unicode edits

We kept the library path. In twelve balanced Linux x86_64 release rounds,
checking adjacent bytes in Inauguration before calling the library slowed
CJK edits by 7–13% and joined emoji insertion by 10%. The extra call frame
raised the guest manifest harness watermark from 1,424 to 1,600 bytes.
All 69,036 cases agreed with Rust on both paths.

Using `Find edited items and more now` with the same offsets and twelve
alternating M5 Pro release pairs, the experiment resolved breaks between
ASCII bytes without building a Unicode cursor. Times include the public
call, UTF-8 validation and copying the result, in ns per call.

| Operation | `3969f2c` | Native ASCII boundaries |
|---|---:|---:|
| Replace | 40.97 [39.61–42.26] | 26.79 [25.89–30.38] |
| Backspace | 39.63 [38.72–41.64] | 25.93 [25.41–26.42] |
| Right | 29.09 [28.44–32.60] | 18.61 [17.93–18.89] |
| Shift-left | 35.05 [34.58–35.80] | 20.86 [20.24–21.22] |
| Select all | 14.75 [14.39–14.97] | 15.02 [14.59–15.32] |

Select-all skips both boundaries. On the original mixed text, Right still
needs the library at the emoji and rose from 59.90 [57.29–64.57] to
62.79 [60.47–76.55] ns. The ranges overlap. Neither experiment measures
frame latency.
