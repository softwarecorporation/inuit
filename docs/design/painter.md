# The painter of the processor

`inuit-soft` draws the same drawing records that the backends of Metal and
Vulkan draw. It fills pixels with the processor alone, in memory the caller
lends, and it allocates nothing. This document states the rules it follows.
The test `crates/inuit-soft/tests/edges.rs` compares each rule with the plain
formula at every pixel, and the pictures of the fixtures are compared with the
pictures the rules gave before they came.

## The rules

1. **A record touches only what it can reach.** The rows and columns a record
   can touch are found first, cut to the rectangle it is confined to. A pixel
   whose centre is outside that rectangle is never drawn. When only part of
   the target is painted again, they are cut to that part as well, so nothing
   is drawn outside it.
2. **A rectangle fills each solid part of a row at once.** An opaque rectangle
   fills the solid part of a row in one span, instead of deciding each pixel.
   - On a row between the rounded corners of the rectangle, the edges are
     straight. The row is solid from one edge to the other, and only a border
     is decided pixel by pixel.
   - On a corner row, the painter subtracts the arc's horizontal reach from
     the left corner's centre and adds it to the right corner's centre.
     It keeps a pixel of margin and stays within the damage bounds.
   - The arc only proposes an extension. The painter tests the first pixel
     on the left and the last pixel on the right independently. Each must
     pass the clip and have full coverage inside the border before that end
     moves. Otherwise the painter checks those pixels one at a time.
   - A horizontal edge can cover part of every pixel by the same amount.
     For a borderless colour with a rectangular clip, the painter checks
     both ends of the span. If both use the same radius and the horizontal
     edge sets the distance at each end, it sets it throughout the span.
     The painter computes coverage once and blends each pixel separately.
3. **A pixel beside an edge is decided without a square root when it surely
   lies inside or surely outside.** The square of its distance is compared
   with a threshold. Only a pixel that the edge truly cuts is given its exact
   distance. On WebAssembly with `simd128`, the core takes a square root with
   a WebAssembly instruction. The painter limits all four corner radii before
   selecting a corner so the compiler can move those limits outside a row of
   samples. Other targets limit only the selected radius and use `libm`.
4. **A pixel that a colour covers whole is written, not blended.** The blend of
   a colour over a pixel divides three times. A pixel that is covered whole by
   an opaque colour is simply the colour.
5. **A glyph and a picture are copied pixel by pixel.** A glyph takes its
   coverage from a mask and its colour from the record. A pixel with an empty
   mask is skipped. The transparency of the colour is applied to that coverage
   once, as the shaders of Metal and Vulkan apply it. Scene glyphs start on
   whole pixels. For a fractional `BLIT` supplied directly, an unmapped copy
   spans from the floored start to the ceiling of the end, testing the clip
   at pixel centres. A span is empty when the rounded end is at or before
   the rounded start. Even a zero or slightly negative extent can therefore
   cover one pixel at a fractional origin. Truncate the destination origin
   toward zero, subtract it from the pixel index and add the integer atlas
   origin. The final row or column can sample a neighbour on the same page;
   skip samples outside the page. A transformed copy instead tests the local
   centre against the glyph and floors its local offset before adding the
   atlas origin. Truncate that sum toward zero, then skip any index outside
   the page rather than repeating the edge. A picture needs positive source
   and destination sizes. Round its destination outwards too, unless a
   transform requires the local centre to lie inside. Map the centre into
   the source, truncate toward zero and skip pixels outside the page. The
   original rectangle determines coverage, including fractional edges and
   rounded corners.
6. **Only what changed is painted again.** [`repaint`](../crates/inuit-soft/src/lib.rs)
   finds the records that differ from the list of the frame before, clears the
   rectangle that holds them all, and draws every record that meets that
   rectangle again, in order. A pixel outside that rectangle keeps what it
   had. When the records of the frame before describe the pixels of the
   target, the result equals a picture painted fresh.
7. **A record of a kind the painter does not know is skipped.**

## Where renderers can disagree

The [shared screens](../../crates/inuit-gpu/tests/parity.rs) compare the
three colour bytes. The fourth screen byte is unused by the
[guest](../../crates/inuit-abi/src/lib.rs). Metal blends that byte with
source alpha on the root target; software sets it to 255 on a painted
pixel. Inside a layer both need real premultiplied alpha.

| Operation | Metal and software on the same records |
| --- | --- |
| Pictures and masks | Both use integer page reads. For a 15.125-point picture starting at 0.875, dropping the first partial column used to lose 8 pixels at 1× and 16 at 2×. The shared test requires exact RGB, including on a turned crop with missing samples. |
| Picture sampling at an exact texel boundary | Stretch a 64-by-1 page of alternating red and blue texels to 33 by 8 points. At column 16, Metal and Core Graphics chose blue at both scales; software chose red. The floating-point coordinate can fall on either side of an integer before truncation. |
| Group opacity | Both round each scaled channel, including alpha, to a byte before blending. Metal keeps the multiply and add separate: for byte 19 and opacity bits `0x3cd79435`, a fused operation gives 0 instead of 1. The [isolated group](abi.md#isolated-groups) test requires half-opacity red over blue to leave 128 red and 127 blue. |
| Gradients | Metal uses `round(mix(...))`. Software adds half a unit before truncating and tests the radial endpoint before taking a square root. Both linear and radial gradients showed one-unit differences. |
| Rounded fills, transforms, shadows and clips | Metal uses vector products and lengths where software uses scalar products and square roots. Rounding near a coverage threshold or a clip boundary can change a sample. |
| Ordinary colour blending | Metal blends into an eight-bit attachment. Software divides the integer sum by 255 after adding 127. Compare after each overlapping draw when isolating a difference. |

The last two rows identify arithmetic to check, not confirmed failures.
Both paths use an integer box filter and the same ordered face tests for
meshes. See [the shader](../../crates/inuit-gpu/src/paint.metal),
[blend states](../../crates/inuit-gpu/src/metal.rs) and
[software loops](../../crates/inuit-soft/src/lib.rs).

The guest can paint every scene operation. The gaps are in making the
records and pages. Its `RenderRequest` starts with View IR, so the caller
must lower source templates first. It accepts context RGBA and paths;
the [host](../../crates/inuit/src/lib.rs) also reads files and data URLs
and decodes PNG, JPEG and SVG. The guest's [single face and scratch
masks](../../crates/inuit-text/src/lib.rs) support variable axes, but lack
family selection, separate static bold faces, fallback fonts and colour
bitmap or SVG glyph pages. The host also shapes complex scripts and runs
full bidirectional layout; see [guest direction limits](abi.md#keys-and-committed-text).
Supplying finished pages for replay bypasses generation.

## What it costs

Each number is the shortest of at least twenty frames of a release build, on
the Mac of 2026-12-21, which was also building other projects. The previous
companion fixture had 780 by 1688 pixels and 253 records: 6 rectangles and 247 glyphs.

| To paint | Before these rules | With them |
| --- | ---: | ---: |
| The companion screen | 571 µs | 435 µs |
| The rectangles of the companion screen | 367 µs | 261 µs |
| The panel | 223 µs | 158 µs |

Of what remains on the companion screen, the full-screen background takes about
116 microseconds, which is the time of writing its five megabytes. The rest is
the rounded cards and the glyphs.

## Partial covers

After [whole draws are removed](architecture.md#draws-hidden-by-a-solid-fill),
the software painter checks up to eight later siblings for one opaque,
square, borderless fill. It paints up to four strips around the fully covered
pixels, keeping the original sampling coordinates and fractional edges.
It skips the search below 256 square pixels, under a transform or across a
group boundary. [Pixel comparisons](../../crates/inuit-soft/tests/occlusion.rs)
cover translucent ink, blur and images. Cut edges still use a square root.

## Why a rounded border can differ by one level

The [GPU parity tests](../../crates/inuit-gpu/tests/parity.rs) allow four
levels per RGB channel. This is a test threshold, not a hardware limit.
Square roots can round differently, but the following two pixels differ even
with identical coverage. The [software painter](../../crates/inuit-soft/src/lib.rs)
blends the fill into the destination, rounds to bytes, then blends the border.
The [Metal shader](../../crates/inuit-gpu/src/paint.metal) combines the fill
and border before the blend unit sees the destination. It skips the first
rounding. Both obey the [effect rules](abi.md#effect-table).

At 390 × 844 and 1×, counting from the top left:

- In `bar/bar.inui` with `empty.json`, pixel (7, 1) has fill coverage 19
  and border coverage 236. Red 22 over white gives 237.639. Software rounds
  that to 238 before applying border red 70, giving 82.518 → 83. Keeping the
  fraction gives 82.491 → 82 on Metal.
- In `scene/scene.inui` with `context.json`, pixel (22, 18) has fill coverage
  204 and border coverage 51. The fill over the background gives RGB
  (89.6, 130.4, 212.2). Blending the border over (90, 130, 212) gives
  (113, 114, 180). Blending over the unrounded fill gives (112, 115, 180).

We kept the single blend. On an M5 Pro, an experimental Metal triangle strip
drew the fill quad then the border quad in one draw call. The second quad
ran the distance calculation again across the box. This removed all 455
one-level differences across [16 example frames](https://github.com/softwarecorporation/inuit/pull/27),
but increased GPU time on both edits and unchanged frames.

The [320-row trace](../benchmarks/renderers.md#repeat-the-320-row-trace)
ran in release mode with Inauguration 0.9.323 on `f0245c8a` and the experiment.
Two exclusive runs alternated order for 24 pairs each, reversing the starting
order on the repeat. Input hashes matched the trace. Both builds produced
identical captures for frames 140, 279 and 280, and undo restored frame 140.
Values are medians [range] of run medians in microseconds. The paired column
takes the median after subtracting within each pair. All 48 pairs count,
including the slow outliers.

| Measure | Single blend | Separate blends | Paired change | Separate slower |
|---|---:|---:|---:|---:|
| Edit GPU | 56.46 [56–263] | 59.10 [59–277] | +2.67 | 45/48 |
| Unchanged GPU | 57.56 [56–264] | 59.36 [59–276] | +2.72 | 40/48 |
| Edit through completion | 382.29 [377–621] | 385.42 [380–638] | +4.43 | 43/48 |
| Unchanged through completion | 268.46 [258–504] | 269.15 [261–508] | +5.91 | 36/48 |
| Edit submission | 169.58 [165–180] | 169.80 [165–178] | +0.14 | 27/48 |
| Unchanged submission | 49.67 [47–52] | 49.42 [46–52] | +0.02 | 24/48 |

## Core Graphics matched neither path at most disputed pixels

Both painters differed from macOS Core Graphics in every frame at both
scales. At 1×, Core Graphics matched software at the bar pixel above
(red 83), but returned RGB (116, 114, 177) at the scene pixel, different
from both. The comparison gives no reason to replace one blend rule with
the other.

The template audit checks native View IR, but Inuit software paints its
PNGs. For an independent pixel reference in **every row** below, a local
probe replayed the same draw records into an 8-bit sRGB Core Graphics
bitmap. It used the same geometry, clips, colors, glyph masks and images,
with an inset fill and an even-odd border ring. Core Graphics uses its own
edge coverage and shadow blur. Whole-frame counts include those differences;
they do not isolate rounding or measure violations of Inuit's tolerance.

The probe ran on `08c83361` with `INUIT_INAUGURATION=off`, Geist Regular
and system fallbacks, at 390 × 844 and 780 × 1688 pixels. Each pair counts
pixels where **software / Metal** differed from Core Graphics in any RGB
channel. The triples count only pixels where the two Inuit paths disagreed:
Core Graphics matched **software only / Metal only / neither**. Counts are
per frame, including repeated borders across contexts.

| Example and context | 1× different | 1× matches | 2× different | 2× matches |
|---|---:|---:|---:|---:|
| bar · empty | 680 / 688 | 8 / 0 / 36 | 1455 / 1463 | 8 / 0 / 40 |
| bar · actions | 1798 / 1806 | 8 / 0 / 36 | 4406 / 4414 | 8 / 0 / 40 |
| bar · running | 907 / 915 | 8 / 0 / 36 | 2107 / 2115 | 8 / 0 / 40 |
| bar · approval | 3348 / 3356 | 8 / 0 / 36 | 7505 / 7513 | 8 / 0 / 40 |
| bar · answer | 3323 / 3331 | 8 / 0 / 36 | 5829 / 5837 | 8 / 0 / 40 |
| bar · results | 3865 / 3873 | 8 / 0 / 36 | 8078 / 8086 | 8 / 0 / 40 |
| effects/Gradient.inui | 39445 / 39447 | 2 / 0 / 38 | 150910 / 150913 | 5 / 2 / 89 |
| effects/clipped.v7.json | 7247 / 7247 | 0 / 0 / 11 | 27381 / 27381 | 0 / 0 / 29 |
| scene.v7.json · context | 260 / 260 | 0 / 0 / 15 | 576 / 576 | 0 / 0 / 30 |
| scene.inui · context | 260 / 260 | 0 / 0 / 15 | 576 / 576 | 0 / 0 / 30 |
| settings/general · default | 1678 / 1678 | 0 / 0 / 20 | 3296 / 3296 | 0 / 0 / 52 |
| settings/general · position-top | 1652 / 1652 | 0 / 0 / 26 | 3103 / 3103 | 0 / 0 / 46 |
| settings/general · position-bottom | 1589 / 1589 | 0 / 0 / 4 | 3020 / 3020 | 0 / 0 / 8 |
| settings/general · compact-mode-on | 1678 / 1678 | 0 / 0 / 20 | 3296 / 3296 | 0 / 0 / 52 |
| settings/general · launch-at-login-on | 1678 / 1678 | 0 / 0 / 20 | 3296 / 3296 | 0 / 0 / 52 |
| settings/general · recent-apps-off | 1678 / 1678 | 0 / 0 / 20 | 3296 / 3296 | 0 / 0 / 52 |
| Total | 71086 / 71136 | 50 / 0 / 405 | 228130 / 228181 | 53 / 2 / 680 |
