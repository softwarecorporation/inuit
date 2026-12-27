# Keeping the pixels of a scrolling list

## Software can reuse visible bands

The opt-in [ScrollCache](../../crates/inuit-soft/src/scroll.rs) moves pixels
inside a retained target. One opaque list of rectangles, masks and pictures qualifies.
Pass the clamped translation in device pixels and change the revision when
the font, scale, mask contents or list identity changes. Replace the cache on
resize. The caller owns both the target and the previous draw records.

Picture bytes can change under the same page number. A stationary picture
therefore damages its bounds even when the records match. During a scroll,
the cache repaints bands that contain a picture in either frame. The other
bands can move without copying or comparing the picture bytes.

[Inauguration](../../inaug/scene/scroll.in) reads the exponent and significand
of each translation. It rejects any nonzero bits below a whole pixel before
subtracting the positions. A move from 0.5 to 1.5 still requires repainting
even though the difference is a whole pixel. The same check allows one
fractional bit for moving clip origins and radii. Both signs of zero pass.

The overlap splits into bands aligned to 128 content pixels. The painter compares
draws and clips in order, then copies matching bands without overwriting
unread rows. When a band fills the stride, one overlapping copy moves all
its rows. Padded or partial rows move separately to leave padding and
stationary columns alone. It repaints changed bands and exposed strips. Fractional motion,
unsupported effects and short history fall back to ordinary painting. A stationary edit
still uses the original damage rectangle. No offscreen pixels survive.

Validated groups that fit in history also use ordinary damage repair, never
band copies. Even identical groups check blur scratch and repaint pictures.
A failed frame or invalid scene drops the history, so the next valid frame
repaints the whole target.

The cache skips rows outside the band before computing horizontal bounds.
It allows half a pixel above and below each row for antialiasing, then
compares clips only inside each draw's bounds in the band. A fixed
viewport edge in the gap between rows does not change the ink. In the
[97 × 521 inset list](../../crates/inuit-soft/tests/scroll.rs), a one-pixel
scroll now repaints 97 pixels instead of 24,832. Cutting the clip through
a button and its mask repaints the affected band too. A changed mask revision
still repaints the entire target.

Under fixed rounded clips, the cache intersects the straight rows for vertical
motion or the straight columns for horizontal motion, including every parent.
Both source and destination must fit. The cache repaints the curved ends.
For diagonal motion, or when opposite corners differ along the motion axis,
the cache inscribes a rectangle in each affected clip. It insets each edge
by 30% of the larger adjacent radius. Within each corner square, the inset
leaves at most 70% of the radius on each axis from the arc centre. The
squared distance is at most 0.7² + 0.7² = 0.98 times the squared radius.
This leaves room to copy pixels even in a circle.

A rounded clip that moves with a row can travel with the copied pixels,
including the corners. Its parent index, dimensions and radii must stay the
same, and both origins must move by the list's exact displacement.
Inauguration checks the origins and radii in half pixels and the dimensions
in whole pixels. Each stays within 2^22 device pixels, so even the sum of
an origin and a dimension preserves half pixels. The midpoint and capped
radius stay on that grid. Other table changes force a fresh
paint. The caller includes the table in history.

In the [rounded row test](../../crates/inuit-soft/tests/scroll.rs), moving
24 clipped rows up 13 pixels under a fixed viewport copies 47,336 of 50,537
pixels. The same count holds with a 7.5-pixel origin and an 8.5-pixel
corner. A quarter-pixel corner disables reuse. The cache repaints the
exposed strip and both curved ends.

In the [horizontal test](../../crates/inuit-soft/tests/scroll.rs), the child
clip sets the left edge at column 19 and its parent sets the right edge at 81.
A five-pixel move in either direction copies 57 columns and repaints 40.
Moving one pixel along both axes copies 73 columns across 501 rows.
The test compares every byte, including row padding, with a fresh render.

The [nested viewport test](../../crates/inuit-soft/tests/scroll.rs) uses
two rounded clips on the 97 × 521 list. Alternating 0 and 4 points at 1.25×
cut painted pixels from 50,537 to 8,924 and median repaint time from 967 to
127 µs. At 1.5× it painted 10,185 pixels in 137 µs instead of 921 µs.
These are medians of six interleaved Linux release runs per build, each
timing 60 calls to `ScrollCache::repaint` after 11 warmups. Every frame
matched a fresh render outside the timer. The unclipped control stayed at
26 µs and 28 µs respectively. This measures software painting, not display.

The [release probe](../../crates/inuit/tests/scroll_pixels.rs) alternated 400
and 412 points on a previous 320-row companion fixture with Geist at 780 × 1688 pixels. It
checked every frame against fresh software pixels outside the timer. Five
Linux x86-64 runs used native Inauguration, discarded five pairs per run and
timed 31 forward changes. The damage path ran first each time. These are
medians of run medians, excluding presentation.

| Work | Damage only | Visible bands |
| --- | ---: | ---: |
| Pixels repainted on the sampled forward step | 1,184,976 | 174,720 |
| Paint, including copies | 3.315 ms | 0.918 ms |
| `set_data` through pixels | 8.908 ms | 6.437 ms |

The probe lent 512 records (32 KiB) to each path. Twelve bands copied
1,141,920 pixels. The gain applies to this software caller only. Neither
the guest ABI nor a GPU window enables the cache. To reproduce, run
`INUIT_INAUGURATION=required cargo test --locked --release -j 2 -p inuit --test scroll_pixels -- --ignored --nocapture`.

On the M5 Pro, switching from row copies at `aa58f26` to one copy per
packed band cut the same probe's median paint time from 428 µs (368–475)
to 300 µs (265–336). All ten alternating release pairs improved and every
frame matched fresh software. The full update was faster in only five
pairs. Six separate alternating pairs under `/usr/bin/time -l` showed
overlapping peak footprints: 65.9–68.9 MB before and 66.7–69.2 MB after
for the whole process, including the damage control and reference frames.
The cache still uses no extra pixel buffer.

Skipping rows outside each band reduced median paint time on the M5 Pro
from 211 µs at `a4c1571` to 202 µs. All 12 alternating pairs improved.
The full update improved in ten pairs (1.64 to 1.59 ms). The damage-only
control took 709 and 704 µs to paint. Both versions copied the same
1,141,920 pixels and matched fresh frames. Six separate pairs showed
overlapping peak process footprints (65.5–67.4 and 65.5–65.7 MB).

## A label edit can reuse the order of decoded pictures

The host keeps files and data addresses in first-decode order. Layout and
paint each check the next page by name before searching from the beginning.
This needs no second index. Reordered or repeated names can still require a
linear search. Context pixels take precedence, and changing the folder or
scale still clears decoded pages. The [retained file test](../../crates/inuit/tests/image_href.rs)
compares reordered, repeated and newly added pictures with fresh frames.

In a 32 × 32 grid of distinct 64 × 64 PNGs, changing one label took
1,574,400 name comparisons per warm frame at `e1f5eee` and 17,951 with
the hints. Neither version read or decoded a file again. Median CPU time
from `set_data` to the `ScreenFrames::show` callback fell from 7.479 to
2.765 ms, or 11.308 to 5.807 ms including software paint. Both allocated
267,262 bytes per edit before paint. These are medians of five alternating
Linux x86-64 release runs using the Rust fallback, 10 warmup frames then
60 edits each, with Geist at 330 × 380, scale 1. Every frame matched fresh
software pixels. Comparison counts came from separate instrumented runs.

With Inauguration required on the Mac, the same five alternating runs took
3.239 ms (3.195–3.404) before and 1.245 ms (1.236–1.261) after, or 4.479 ms
(4.423–4.505) and 2.286 ms (2.268–2.339) through software paint. Both builds
allocated 267,262 bytes per edit and held 56,006,753 live heap bytes after
warmup. Each run compared both label states against fresh pixels and checked
all page addresses. With only 32 pictures the paint ranges overlapped
(86–92 µs and 84–88 µs). These timings exclude display and file decoding.

## What a frame costs before pictures

The [probe](../../crates/inuit/examples/pictures.rs) used a previous companion
fixture with Arial face 0 at 390 × 844 points, scale 2. The edit appended `!`
to a label.
The scroll cycles the five actions to 320 rows with distinct IDs and changes
`inuit.scroll["screen/#0"]` from 400 to 412 points. It moves the top of
item 5 from 19.886 to 7.886 points. The two frames differ; a repeated request
would test the whole-frame shortcut instead.

Release build at `de57573` on the shared 15-core Apple M5 Pro, 22 December
2026. Each run alternates the two states, discards five pairs and takes the
median of 31 forward changes. Times are the median and range of five such
runs, in microseconds. The host load average was 38 at the start. Treat
these as baselines, not a speed ranking.

| Change and path | Replayed / scene | Pixels repainted | Frame µs (range) | Paint µs |
| --- | ---: | ---: | ---: | ---: |
| Edit, software | 37 / 254 | 92,418 | 191 (187–216) | 124 |
| Edit, Metal | 3 / 254 | 125 | 2,706 (2,681–2,903) | 2,514 |
| Edit, guest payload | 3 / 254 | 125 | 486 (309–561) | unavailable |
| Scroll, software | 328 / 328 | 1,184,976 | 7,855 (5,993–9,267) | 2,938 |
| Scroll, Metal | 327 / 328 | 1,316,640 | 5,135 (4,744–5,484) | 2,681 |
| Scroll, guest payload | 328 / 328 | 1,184,976 | 645,750 (514,512–1,280,470) | unavailable |

Run `cargo run --release -p inuit --example pictures -- <existing-directory>`
from the workspace root on macOS. It writes the IR and four contexts for
the payload. The host timer starts before `set_data`, including parsing the
entire context even for scroll, and stops when pixels are available inside
`ScreenFrames::frame`. Paint starts when the records are ready. This is a
data-driven scroll, not wheel-event latency. The probe checks every output
against fresh software outside the timer, exactly on CPU and within four
levels per colour channel on Metal.

Software here calls `inuit_soft::repaint` on retained pixels. The probe
reuses the previous records only when every mask has an unchanged nonzero
page mark. A replacement mask can change the ink without changing the blit.
The guest instead invalidates only the old frame-local path blits, keeping
its stable glyph slots. The software painter compares
records by index, so an added glyph shifts later records. The guest and
Metal first match the identical tail. Replay counts mean records whose
clipped bounds intersect damage, not records scanned or GPU draw calls.
The probe checks the software rectangle against the painter's area and uses
Metal's [scissor selection](../../crates/inuit-gpu/src/damage.rs) with
stable page marks. The scroll exceeds 16 scissors. Metal clears to the
first record's white instead of drawing it. Pixels count cleared area, not
overdraw. Metal's `render` time **includes** a full 1,316,640-pixel copy,
texture allocation, completion and CPU readback even for the edit. Those
copies are outside the repaint count. This does not time window presentation.

The guest numbers time the actual freestanding `x86_64-unknown-none`
payload **under Rosetta**, not native Space or a host build of the ABI.
The shared Mac's load rose from 55 to 83 during these runs. The scroll
times vary by 2.5×, too much to attribute a small speedup to pictures.
The payload weighed 1,507,568 bytes plus 1,711 fixups (Rust 1.98.1,
Inauguration 0.9.322, binary SHA-256 prefix `5190ac4775e7`).

An x86_64 C caller applied the [manifest fixups](../../scripts/inuit_payload.py),
then timed only `inuit_render_cached` with the same documents, revision 1,
32 MiB each for cache and scratch, and one persistent target of stride 3,120.
Every call returned success, missed whole-frame reuse and matched a fresh
`inuit_render` byte for byte. The report counts all records. To count replay,
the probe read the two retained lists after warmup (immediately after the
80-byte private header at this revision), aligned the common suffix and
intersected the new draws with the union box of changed bounds. The boxes
were [248, 253) × [401, 426) and [39, 741) × [0, 1688). Both areas matched
`RenderCache.repainted` in every run. The header offset is not an ABI.

## A picture owns a rectangle in the list

This is a proposal. Today [a live screen](architecture.md#what-a-live-screen-keeps)
can reuse records, and [Metal](architecture.md#what-metal-redraws) can reuse
the target. Neither can move the ink of one row independently of the target.
Follow [Core Animation](../research/core-animation.md#drawing) for what to
keep together, [WebRender](../research/webrender.md#picture-caching-follows-the-content)
for where to put it and [Chromium](../research/chromium-viz.md#drawing) for
the distinction between damage to a tile and damage to the displayed frame.

Take one contiguous run in paint order for one scrolling list. Start with
plain rectangles and glyphs on a known uniform opaque base. The companion's
white page can supply that base where nothing else intervenes. Include its
colour in every tile. A rounded button alone cannot supply it. Baking a
translucent subtree over black and then copying it onto white changes both
the backdrop and integer rounding. Leave fixed headers and overlays in their
original order, outside the run. Keep the complete scene for hit testing,
export and fallback. Never recover a tile by copying a final frame containing
an overlay. A removed cover must reveal the previously hidden draws.

Divide content into full-width bands 128 device pixels high. For a vertical
scroll, add the **laid-out, clamped** offset to the viewport before dividing
by 128. At offsets 800 and 824 pixels the visible indices are 6 through 19
both times. Bands 7 through 18 are complete in both frames. The leading
partial band loses 24 pixels; the trailing one gains 24. In the two guest
lists, comparing the draws after the white page with the offset added to y
and clips cut to the shared interval [824, 2488) matched all 14 bands.
That is potential reuse, not a measured saving. A tile remembers
only pixels actually rendered: scene construction omits offscreen rows. Copy
the intersection with its valid interval and replay the exposed strip from
current records. Split crossing draws with disjoint integer scissors. Do not
prepaint missing rows. Keep one band either side for reversal only if space
remains after the visible set. This is a starting geometry to measure, not
a claim about optimal tile size.

## When a hit is safe

Index by screen and list identity, tile index, device width, raster scale and
pixel format. Compare the ordered draws intersecting the reused interval in
content coordinates, including ink overhang, fractional positions, effective
clips, colour, mask coordinates and page generations. Intersect clips with
the common interval before comparing: the outside viewport edge moves.
Preserve fractional phase; require an exact whole-device-pixel translation
of the draws. A hash can reject a candidate, never prove equality. The same
node number, page address or text does not prove the same pixels. A changed
row invalidates every band its old or new ink touches. Reflow can change all
following bands. Forget the set on resize, scale, font or atlas replacement,
device loss or an uncertain frame. Do not publish a failed build.

Bypass images without reliable revisions, nested scrolling, rounded ancestor
clips, transforms, meshes, isolated groups and filters initially. A later blur
implementation must include the filter's input halo in the dependency check
and invalidate neighbouring outputs even for a clean row. Until then replay
the original filtered scene. Keep today's conservative [opaque-cover test](architecture.md#draws-hidden-by-a-solid-fill);
do not infer opacity from a tile's bounds or reorder surviving draws.

## One draw for a hit

Scene version 6 reserves kinds 9 and 10 for perspective meshes. Propose
**version 7, kind 11** for an opaque, unscaled, pixel-aligned copy. In the
64-byte record, `rect` is the destination, `clip` the current scissor,
`detail` the equal-sized source rectangle and `extra` a checked page index.
All other fields are zero apart from the operation. The frame's page table
pins a slot and its generation, never a pointer in the record. Validate the
format, extents, stride, byte range and generation before writing. Reject a
malformed external scene. A local miss instead keeps the original draws.
Emit the compact list only for a painter with all its pages; older readers,
Vulkan until supported, and ordinary scene exports get the original scene.
Never export a process-local texture name. A portable export would need the
actual pixels in caller memory and an agreed page format.

Compare original scenes for output damage first. For each damaged region,
replace only fully validated spans of the run with one copy per tile span.
Replay uncached spans in order. A scroll still writes the moved destination
pixels even on a hit. Count copies separately from freshly rasterized pixels.
An unchanged frame needs neither. A fresh destination must reconstruct the
whole visible frame, including clean tiles.

## Memory belongs to the painter

Software takes a fixed slice of caller memory for BGRX rows and a bounded
directory. A 780 × 128 band takes 399,360 bytes; 14 take 5,591,040 bytes,
16 take 6,389,760, before metadata and dependency records. Use checked size
arithmetic and whole slots. Copy rows without touching stride padding. Evict
the least recently used unpinned band, never a source still needed this
frame. At zero capacity, or when every slot is busy, draw normally.

Metal uses the same limit in bytes for private renderable, shader-readable
textures of the target format. Rasterize a miss offscreen and sample a hit
one texel per pixel without blending or filtering. Pin reads and writes
through command completion; only a successful completion publishes a tile.
Keep the existing full drawable copy and the existing fallback on allocation
failure. No CPU readback belongs on the presentation path.

Space need pay **zero additional required bytes**. Keep the 48-byte
[cache](guest-cache.md) and its current sizing contract. Offer optional
storage separately in a negotiated entry point, never take it from existing
scratch or the mask store. Charge the directory, retained dependencies and
pixel slots to that storage. No allocation or unwinding. A short optional
pool loses hits; a short required buffer still reports `NO_ROOM`. Retain
the identical-input return before any tile lookup. Measure the linked payload
size as well as cache bytes before enabling this path.

## What would justify enabling it

Compare against a fresh full render after forward scroll, reversal, a row
edit at a seam, a changed page at the same address, cover removal, blur,
resize, eviction, a failed frame and a zero-slot run. Require byte equality
in software and against the same Metal painter, including outside damage.
Repeat the baseline with cold and warm tiles, reporting hits, raster and
copy pixels, records, peak storage and frame time. Keep the simpler path if
validation and copies cost more than the draws saved.
