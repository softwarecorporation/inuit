# Benchmarks of Inuit against GPUI and Rune

**One screen, three renderers, one Mac under load.** Machine load: load average between 80 and 98 on 15 processors while the runs of the first table were made, and between 34 and 49 while the runs of the second were made. The screen is Rover's companion screen, `examples/companion/CompanionScreen.inui` with its context, in Geist, on a white page of 390 by 844 points at the scale 2, which is 780 by 1688 pixels. Each cell gives the shortest time and the median, in microseconds unless it says milliseconds, over 120 frames in each of five runs, or over the one first frame of each run. Every run was made with a release build by Rust 1.99.1 on an Apple M5 Pro.

![Time of a frame of the companion screen in Inuit, GPUI and Rune](renderers.svg)

The chart shows Inuit after the changes of 2026-12-22, and GPUI and Rune as
measured.

| Measure | Inuit | GPUI 0.2.2 | Rune |
| --- | ---: | ---: | ---: |
| A steady frame: the processor's time | 420 / 582 µs | 267 / 314 µs | 81 / 255 µs |
| A steady frame: the graphics processor's time | 307 / 310 µs | 242 / 290 µs | 332 / 334 µs |
| A frame after one row changed: the processor's time | 81 / 148 µs | 364 / 426 µs | 230 / 492 µs |
| A frame after one row changed: the graphics processor's time | 307 / 309 µs | 241 / 244 µs | 331 / 335 µs |
| The first frame: the processor's time | 44.5 / 56.0 ms | 132.5 / 134.0 ms | 29.8 / 36.5 ms |
| The first frame: the graphics processor's time | 651 / 954 µs | 581 / 583 µs | 1073 / 1080 µs |

Three things to read the table by:

- **GPUI's processor's time leaves out a wait.** Its renderer waits for a
  drawable of its window, which is waiting for the screen and not work. With
  that wait a steady frame of GPUI takes 292 / 357 µs.
- **Inuit's steady frame is made anew.** It is made with `Host::frame`, which
  reads the screen, lays it out and writes its records again. A screen that
  keeps its rows, `ScreenFrames`, is asked for a frame after it is given the
  same data again: that costs 61 / 122 µs. Only Inuit's program makes such a
  frame; Rune is asked for a steady frame the way a program asks Rune for one.
- **Some frames read a shorter time of the graphics processor.** 23 of Inuit's
  600 steady frames read between 132 and 200 µs. The other 577 read about
  307 µs.

Under a lighter load the shortest times were close to these and the medians were
shorter. With the load average between 34 and 49, five runs of each gave:

| Measure | Inuit | GPUI 0.2.2 | Rune |
| --- | ---: | ---: | ---: |
| A steady frame: the processor's time | 438 / 731 µs | 243 / 289 µs | 116 / 238 µs |
| A steady frame: the graphics processor's time | 307 / 311 µs | 240 / 244 µs | 331 / 333 µs |
| A frame after one row changed: the processor's time | 62 / 174 µs | 322 / 391 µs | 207 / 417 µs |
| A frame after one row changed: the graphics processor's time | 307 / 309 µs | 238 / 244 µs | 331 / 333 µs |
| The first frame: the processor's time | 37.8 / 49.4 ms | 81.6 / 97.1 ms | 30.9 / 38.3 ms |
| The first frame: the graphics processor's time | 652 / 653 µs | 582 / 585 µs | 798 / 1084 µs |

The other measures of Inuit are in the [Benchmarks](../README.md#benchmarks)
section of the README. Inuit's own `bench.rs` times each stage of the screen in
a loop of its own: on the same Mac `frame` took 240.4 / 371.0 µs and `metal`
20.1 / 59.3 µs. Timed one after the other they add up to less than a frame
measured whole, which is the first row of the tables.

## What was measured and how

The revisions are Inuit `86663806c5304d9d30fe7a178dd06f7c23a2f5e0`, GPUI 0.2.2
from crates.io, which is the version Rover's `gpui = "0.2"` resolves to, and
Rune `2e1b499dfbc364ae6028f4c60e77cdf2c4dac4ac` of
`https://github.com/anomalyco/rune`.

**The measures.** A steady frame is the processor's time from the data of the
frame being ready to its command buffer being handed to Metal, after twenty
frames of the same data. A frame after one row changed follows a change of the
second row's label from “Remind me” to “Remind me!” or back. The first frame is
the first a program draws, which makes the pipelines and the glyph masks. The
graphics processor's time is read from the start and the end of the command
buffer of the frame, as Metal reports them.

**Inuit.** A program draws the screen with Inuit into a texture. A steady frame
is `Host::frame`, which reads the View IR with its context, lays the screen out
and writes the drawing records (`crates/inuit/src/lib.rs:563`), followed by
`Renderer::commit`, which gives the records to Metal
(`crates/inuit-gpu/src/metal.rs:200`). A frame after one row changed starts at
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
lengthen it. By that clock a steady frame is 421 / 560 µs for Inuit,
318 / 380 µs for GPUI and 83 / 255 µs for Rune.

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
  the glyph masks it has made.
- **A screen of Inuit that keeps its rows costs less.** Asked for a frame after
  nothing changed it takes 61 µs, and after one row changed 81 µs, against
  420 µs for a frame made anew.
- **Rune's steady frame costs a third of its changed frame: 81 µs against
  230 µs.** The default features of Rune include `retained-paint`, which reuses
  the paint of a frame whose elements did not change.
- **GPUI draws the whole screen again after a change.** In this measurement a
  change in one row made it build, lay out and draw the whole screen, so a
  frame after one row changed costs it more than a steady frame. It keeps the
  shaped lines of text from one frame to the next, which Inuit does not.
- **The time of the graphics processor does not fall after a change for any of
  the three.** It is 307 µs for a changed frame of Inuit as for a steady one,
  about 240 µs for GPUI and about 331 µs for Rune.

## Inuit after the changes of 2026-12-22

The first tables were measured before three changes to Inuit, each described in
the [Benchmarks](../README.md#benchmarks) section of the README: a layout keeps
what it measured, Metal clears to the colour of a record that covers the whole
target, and a node outside the screen writes no record. The shortest times
after them, with the load average between 34 and 92:

| Measure | Inuit after the changes | GPUI 0.2.2 | Rune |
| --- | ---: | ---: | ---: |
| A steady frame: the processor's time | 96 µs | 244 µs | 96 µs |
| A steady frame: the graphics processor's time | 139 µs | 244 µs | 333 µs |
| A frame after one row changed: the processor's time | 66 µs | 347 µs | 158 µs |
| A frame after one row changed: the graphics processor's time | 138 µs | 243 µs | 331 µs |
| The first frame: the processor's time | 38.9 ms | 81.6 ms | 30.9 ms |
| The first frame: the graphics processor's time | 449 µs | 582 µs | 798 µs |

## The same screen made heavier

The screen was made heavier in two ways: with 20, 80 and 320 rows in place of
five, and with a paragraph of about 600 and 6000 characters in place of one
line. The rows run past the bottom of the page. Each number is the shortest
processor's time of a steady frame in microseconds, then the shortest time of
the graphics processor.

| Workload | Inuit after the changes | GPUI 0.2.2 | Rune |
| --- | ---: | ---: | ---: |
| 5 rows | 96, 139 | 244, 244 | 96, 331 |
| 20 rows | 239, 204 | 457, 314 | 148, 429 |
| 80 rows | 712, 205 | 1109, 315 | 245, 423 |
| 320 rows | 2787, 208 | 3801, 314 | 530, 429 |
| A paragraph of 600 characters | 124, 152 | 332, 243 | 126, 329 |
| A paragraph of 6000 characters | 498, 170 | 411, 278 | 223, 333 |

The load average was between 34 and 44 for Inuit, between 75 and 140 for GPUI
and between 34 and 37 for Rune.

- **All three leave out what lies beyond the screen.** Their time on the
  graphics processor barely moves from 20 rows to 320. Inuit writes the same
  378 records for 20, 80 and 320 rows, GPUI the same 363 glyphs and Rune the
  same 377 records.
- **The processor's time grows with the rows.** From 20 to 320 rows a frame
  costs 8.5 µs more per row in Inuit, 11.1 in GPUI and 1.3 in Rune. Rune asks
  for far less per row; Inuit reads, lays out and builds every row again, even
  one that writes no record.
- **A long paragraph costs Inuit more than Rune.** A paragraph of 6000
  characters takes 498 µs in Inuit and 223 in Rune. Inuit measures every text
  of a frame twice, once at the width of its column and once at its own width,
  and a long paragraph makes that visible.
- **A list of 320 rows needs more than four megabytes of working memory.** A
  host has four megabytes, and its frames then fail with an error that says how
  many bytes were needed. `Host::with_room` makes one with more, and these
  numbers were taken with one of sixteen.

## How the pictures differ

The three pictures of the screen have the same geometry to within one point.
Inuit's five rows start at 131.5, 193.5, 255.5, 318 and 380 points from the top,
and GPUI's and Rune's at 131.5, 193.5, 255.5, 317.5 and 379.5. The white of the
page and the grey of the rows are the same.

- **GPUI draws every line at the regular weight of Geist.** Inuit and Rune draw
  the title and two headings at the weight 600 and the labels of the rows at
  500. GPUI 0.2.2 chooses one face for a family by weight
  (`src/platform/mac/text_system.rs:140`), and `Geist[wght].ttf` is one face, so
  the weight axis of the font is never set.
- **Inuit's text is lighter.** For the subtitle, which all three draw at the
  regular weight, the ink summed over the line is 15 % less in Inuit's picture
  than in GPUI's or Rune's. For the title Rune has 12 % more ink than Inuit.
- Between 1.3 % and 2.3 % of the pixels differ by more than 32 in one channel
  between any two of the pictures.

## What was not measured

- The weight of Geist in GPUI. The screen was drawn with the one variable font
  that Inuit draws it with. The static faces of Geist kept beside it would give
  GPUI a bold face.
- A frame of GPUI that is not paced by the screen. Its renderer waits for a
  drawable on some frames, and that wait is left out of its processor's time.
- The time the graphics processor spent on the pipelines of Rune before the
  first command buffer of its first frame.
- A frame asked for after nothing changed, through a screen that keeps its
  rows, for GPUI and Rune.
- On the lighter load, the lines of Inuit's five runs: a later run overwrote
  them, and only their shortest times and medians remain.

## How to repeat it

Inuit's stages are measured by `cargo run --release -p inuit --example bench`,
as the [Benchmarks](../README.md#benchmarks) section of the README describes.

The programs that measured Inuit, GPUI and Rune against each other are not in
the repository. Each prints one line for a frame: the time by the clock of the
wall from the data being ready to the command buffer being committed, the time
by the clock of the process, the graphics processor's time read from that
buffer, and the number of drawing records. Inuit's program uses the crates of
Inuit as they are. GPUI's program uses the elements of GPUI in a window whose
layer is told the scale 2. Rune's program calls `rune::render::{Gpu, Offscreen,
Renderer}` and `Runtime::frame` and gives the drawing records to Rune's
renderer. A run measures one program at a time: the first frame, then 140
frames of the same data, then 140 frames that alternate one changed row.

These are frames on a shared Mac. The shortest times are the steadiest figures,
and the medians rise with the load: between the two tables the load average
fell from about 90 to about 40, and the median of a steady frame of GPUI fell
from 314 to 289 µs. The results do not rank the renderers on other screens,
with other fonts or on another machine, and the three pictures are not the same
pixels.
