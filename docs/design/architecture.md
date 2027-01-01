# The architecture of Inuit

Inuit draws screens that are described in `.inui` files. This document names
its parts, says how one scene reaches three different drawing backends, and
lists the milestones in order.

The companion measurements below used a previous fixture, not the current example data.

## What the host keeps

The reader records each parent while expanding loops and conditions. Grouping
assigns child ranges once, without rescanning descendants when a stack or
button closes. It moves nodes in place, reusing the traversal stack to track
their destinations. This saves a second array of nodes. Paths, loop rows and
point sizes use the original index map. Once the reader has remapped them,
it returns all four temporary index arrays to the arena. Label links and
layout can reuse those 16 bytes per node. A short arena must still fit the
arrays during [grouping](../../crates/inuit-core/src/lower.rs).

`Host::frame` can replay one owned screen when the IR and context bytes,
viewport and scale match. Changing the fonts, fallbacks or picture folder
invalidates it. Capture finishes the snapshot's string, class and inline
buffers before linking the saved nodes to them. Each replay borrows those
nodes directly from the snapshot and rebuilds only the layout in scratch.
The snapshot reuses the tail of its glyph and cell arrays
when the next label has identical local positions. The two arrays match
independently. Inline links take the normal path because the saved
paint runs omit actions. Inputs, pictures, semantics, warnings and plain
guest cells also bypass replay. The snapshot never borrows JSON or the last
frame's arena. See [the cost of replaying styled text](../benchmarks/renderers.md#replaying-styled-text).
The host caches decoded images by name. A [change of folder](../../crates/inuit/tests/image_href.rs)
or scale clears that cache before the next layout resolves relative names.
After a successful layout, the host budgets 4 MiB for file entries, names
and decoded pixels. It keeps every file in the layout, even when clipped
or over budget, then keeps earlier pages that fit. A failed measurement
discards only the files it appended to the cache. Paint resolves
picture names after this pass, so page numbers belong to one frame only.

Hidden subtrees do not participate in layout. Their files can stay cached
even across an empty screen, but pressure can evict them. A name that
returns after eviction reads the file again. A cached name keeps its old
pixels even if the file changes on disk.

For inline RGBA pictures, the host and guest use the resolved binding address
for both layout and drawing. In a loop, `row.photo` can name `rows[0].photo`
and `rows[1].photo` on successive turns. The node's `src` and its inline
picture's `name` borrow the same slice. The host and guest resolve sizes
through `image_size` using the same slice identity as drawing, so a file
with the same spelling still resolves separately. Both use `inuit-core`'s
`inline_picture` with a separate hint per pass. It checks the last picture
and the next one before scanning for an out-of-order source.
Public layout still matches caller-supplied pictures by name, even across
independent copies.

An idle `ScreenFrames::frame` can submit its previous records again when
there is no input, pending update or layout callback. The host keeps the
accessibility controls. After a release clears the pressed state, the host
checks the pointer against the final layout before saving the frame. A change
in the cursor, a hover rule or a scroll offset clamped by that layout still
requires another pass on the next call.

When a pointer pauses over a plain row button, the next press at that same
pixel can use the published row identity and draw the held state directly.
An intervening input, model edit or viewport change discards the hit. The
release still checks the row under the pointer against the one pressed.

An edit still binds the document and visits its nodes. Unchanged branches
lend their glyphs and cells until the frame ends. When saving the frame,
the host checks the layout memo before reading a node and its placement.
It skips both reads for a reused placement.
The host keeps one layout input per node and updates it in place. Pending
placements replace the old ones after those borrows end. Staging grows up
to the node count. A cold frame hands its buffer to the retained tree, and a
resize with the same node count reuses that buffer for the new placements.
When a long list shrinks, the host releases excess layout, reader, control
and redraw storage. It keeps small buffers and ordinary growth room.
The reader checks each row's keys once for all its spoken parts. It borrows
the keys for both ordered and reordered matches. Only new identities copy
the template and keys into fixed-size slices. A label or event edit at the same
position gets a fresh number in place. The reader saves the original index,
number and only the strings the edit replaces. The slot still owns the
template, keys, part and any unchanged name or event. Reordering a later
suffix leaves earlier slots intact. Before a later pass can overwrite a
borrowed string or move its slot, the reader saves the complete action.

A positional part also gets a fresh number when the same uniquely keyed
item in a single loop switches arms of one conditional.
Neither arm can move elsewhere in that item's remaining actions. The reader
moves the old action into the rollback buffer without cloning it. Later edits
to positional parts with the same single-key scope use the same move in that
pass. For other edits after a switch, possible link swaps or row moves, the
reader indexes the remaining actions.
The index uses one slot per remaining action.
A match takes the old identity and number once. The reader writes both
matches and new entries directly into the original list in reading order.
Removed actions expire when the replacement is published, even if the same
item returns later. If a hit pass changes the reader and a later pass fails,
the host restores the last published actions from their order and the entries
the pass retired. An unchanged scroll needs neither. Events already delivered
are not replayed.
With no pending data update, the host keeps published reader keys and actions
and updates their bounds if every pass rebinds only scroll offsets. A final
scroll pass alone cannot rule out a row reorder earlier in the same frame.
For inline links, each reader walk reuses a span map and rectangles across
rows. It collects bounds in visual cell order and emits controls in spoken
order. Focus and activation look up the spoken group directly.
When scrolling moves a clipped stack, layout replays its local offsets and
updates its descendants' rectangles, clips and warnings in order. It does
not estimate row heights or drop offscreen controls. The host reader skips
projection for a clipped box with nonnegative dimensions wholly outside the
viewport only when neither the control nor its ancestors have a transform.
The guest reader already intersects untransformed controls with the viewport.
The scene saves runs before removing covered glyphs so moving a cover can
reveal them again.

With an empty shaping cache the host can split a batch of at least 16
distinct labels with the same face across the caller and one worker. A
known width also lets them break lines independently. Layout checks the
actual width before taking those lines. With an empty atlas, batches of at
least 32 eligible outlines can rasterize in parallel. The host skips
transparent text, spans and placeholders and the descendants of groups
with zero opacity before scheduling that work. Only the scene packs
masks, in draw order. The guest uses its own serial mask source and keeps
complete runs. See `parallel.rs`, `masks.rs` and `replay.rs` in `crates/inuit/src`,
the fractional scroll test in `inuit-layout` and `inuit-scene/tests/viewport.rs`.

`Host::with_device_layout()` uses the GPUI binding's pixel grid. Keep the
fractional layout for reuse. For paint, hits and accessibility, add each
rounded local offset to the placed parent, but compute sizes from the two
rounded screen edges before placement. For example, a parent at 262.5 px
and a child inset of 7.8125 px put the child at 263 + 8 = 271 px, not 270.
Clips follow the placed boxes. Text, caret and selection move together.
A changed parent can move a child's pixels even when its measured rectangle
stays put, so the host discards affected draw runs before reusing them.
`Host::with_rounded_layout()` still rounds absolute edges in logical points.
The default host keeps fractional coordinates. See the [live clip and hit
tests](../../crates/inuit/tests/overlay.rs).

`Host::with_aligned_baselines()` rounds a plain text block's vertical origin
once in device pixels. The scene adds back half the font's line gap so that
the ascent and descent alone center the ink, then floors each baseline.
The GPUI binding requests this when painting. Measured glyphs, line advances,
input fields, inline spans and default hosts keep their original coordinates.

The GPUI binding's optional `gpui-wrap` feature selects a separate line breaker
on its own host. The serial pass and cold workers shape common Latin punctuation
in separate spans at grapheme boundaries before measuring in logical points.
This keeps kerning within a word even when it wraps, but prevents a ligature
across a boundary such as the hyphen and `>` in `->`. Like GPUI on Linux,
the shaper divides each adjusted glyph advance by the font's units per em
before multiplying by the logical font size. Only a host requesting logical
measurement tracks sizes that do not survive a round trip through device
pixels. The reader groups those exceptions by node index. Direct edits keep
the same indices; serial and parallel shaping use the recovered points as
their cache key. Device styles and View IR stay unchanged. Interior breaks use glyph
positions. The final break uses the sum of word widths, counting blanks
separately. Both compare in points. Tabbed paragraphs resolve four-space
stops in em units before scaling each advance. They bypass the independent
span cache because a tab depends on the preceding text. Placement converts glyphs and input
stops to device pixels once. The cache distinguishes
these runs from the ordinary shaping used for a line clamp. On a serial miss,
the host can reuse repeated spans in its existing 8 MiB shaping cache. The
first split allocates a 4 KiB history inside that limit. It tracks hashes
only to decide what to keep; reuse still requires the full text and font key.
An edit retires replaced spans, and a scale or font change clears the cache.
Uncached spans write directly into the label's glyph and cluster buffers.
Without fallbacks, printable ASCII spans of one label share a HarfRust shaper
and clear its input buffer between spans. Neither survives the label.
Compiling the feature alone does not change another host's breaks. See
`crates/inuit/tests/leading_clamp.rs`.

`Host::with_quarter_pixel_text()` rounds the line's horizontal origin to a device
pixel and rounds each relative pen down to the nearest quarter pixel. The atlas
translates the outline before computing bounds and coverage. Both cold workers
and serial misses key the mask by that phase, bypassing the scene's whole-pixel
shortcut. Colour strikes, default hosts and the freestanding guest keep whole
pixel placement. Shaping and line breaks do not change.

## Perspective inside one box

The two buttons in [mesh.inui](../../examples/effects/mesh.inui) cross in
depth. Neither child can paint last across the whole box. Instead, one
[mesh draw](abi.md#perspective-meshes) resolves the nearest opaque face at
each pixel after the stack's fill and before its border. A miss preserves
the background. No other draw shares this depth test.

The [sampler](../../crates/inuit-scene/src/mesh.rs) applies the inverse group
map and clips before casting a ray from the origin. In local coordinates
the ray points along `(2(x − cx), 2(y − cy), focal × min(width, height))`,
where `(cx, cy)` is the centre of the box. The signed determinant gives
the winding. Both windings count, including the edges. Skip zero-area hits
and faces wholly outside the inclusive depth interval. Compare the ray
intersection with a plane only when the face crosses it. Reconstructing
the depth of a flat face can round it onto the wrong side of a plane.
Compare depths by cross multiplication, keeping the first face on a tie.
[Metal](../../crates/inuit-gpu/src/paint.metal) and [Vulkan and GLES](../../crates/inuit-gpu/src/paint.comp)
keep the order of the binary32 operations so a shared edge stays put.

The [software rasterizer](../../crates/inuit-scene/src/mesh/raster.rs) keeps
up to 64 projected rectangles on the stack (1,024 bytes). Between successive
rows and columns of their edges, one 64-bit mask names the candidate faces
in table order. It skips empty bands. A transformed box tests the bounds
after mapping each pixel. A full set of overlapping bounds tests every
face directly. No path needs a depth texture or per-pixel allocation.

The host and guest use the same ray for a tap. [Reader bounds](../../crates/inuit-abi/tests/controls.rs)
enclose the device pixels each object wins after clipping and depth testing.
One walk computes the bounds of all children of a mesh. Keyboard traversal
skips objects with empty bounds. A [pending press](../../crates/inuit/tests/mesh.rs)
checks them again after resize. As for ordinary controls, reader visibility
does not subtract later 2D siblings. Pointer hits still follow paint order.

The [GPU comparisons](../../crates/inuit-gpu/tests/parity.rs) cover shared
edges, camera planes, motion and a rotated mesh. The [freestanding test](../../crates/inuit-abi/tests/selection_qemu.rs)
uses an independent integer projection to check all 22,400 pixels of a
fixed camera, both directly and after scene replay, plus 16 tap results.

## Turning and scaling a group

Layout stays in device pixels before transformation. A turn moves the box,
its children, ink and clips together, without moving its siblings in layout.
Crepuscularity Native 0.7.0 (`src/style.rs:732–771`) resolves `rotate-12`
to `rotate` in degrees, and `scale-150`, `scale-x-75` and `scale-y-2` to
`scaleX` and `scaleY`. Use those numbers directly: Native divides a class
value above 10 by 100 and leaves other values alone. It has no origin field.
Read `origin-center` (default), the four edges and the four corners such as
`origin-top-left` from the classes. Choose that point on the laid-out border
box, scale along its axes first, then rotate clockwise in the y-down plane
and restore the point. Apply the innermost transform first. Snap quarter
turns to exact axes. Negative factors reflect; a zero factor collapses the
subtree, leaving its layout space but no ink or hit area.

Transformed groups without a mesh use **scene version 5**. Keep the
68-byte descriptor, the table suffix, 64-byte records and version 4 nesting
limit. Identity transforms add nothing. Reuse begin (7) and end (8) so the
existing hidden-draw rule still applies. Kind 1 keeps its version 4 meaning.
Kind 2 replaces the redundant viewport with the **absolute inverse** from
screen to layout coordinates, including all enclosing transformations:

| Begin words | Kind 2 |
| --- | --- |
| 0–1 | Operation 7 with parent rounded clip index in the high bits; kind 2 |
| 2–5 | Finite binary32 coefficients a, b, c, d |
| 6–9 | Parent rectangular clip, in the parent's coordinates |
| 10–13 | Finite binary32 offsets tx, ty, then two zero words |
| 14–15 | Device-pixel blur radius and opacity as in version 4 |

The guest saves the current mapping at begin, replaces it for kind 2 and
restores it at end. Kind 1 inherits the mapping. The initial mapping is the
identity. For each screen pixel centre (x, y), evaluate `(a*x + b*y) + tx`
and `(c*x + d*y) + ty` in that order, rounding each operation to binary32
without contraction. The producer computes the inverse once, so no guest
needs trigonometry or repeated matrix products. Reject an unknown kind as
`UNSUPPORTED` with its number, or a singular or nonfinite map, nonzero
reserved word or malformed pair as `INVALID`, before export or paint.

Evaluate shapes, gradients and clips at that local point. A mask or image
uses the texel containing the mapped sample, with half-open edges. Sample
the original page once, even under nested transforms. Start a fresh clip
chain at each change of coordinates: local clips turn with the group;
ancestor clips apply to its result in the saved parent mapping. Reconstruct
local clips from the clipping boxes, not an intersection already made across
coordinate systems. Cull only after mapping bounds to the screen: a child
outside the original viewport can turn into view. Isolate in screen pixels,
then apply any blur and opacity once as below. Repaint the full viewport
when a group marker changes or damage falls inside a transform. An unchanged
transform elsewhere does not enlarge the damage of a sibling.

### A stretched edge still fades over one device pixel

Let J be the linear part `[[a,b],[c,d]]` of the absolute inverse. At the
local sample take the signed distance D and outward unit normal `(nx,ny)`
of the rounded box. Use the same `across` and `down` as `inuit_soft::distance`.
Normalize their positive parts and restore the signs of the offsets from
the box centre. If both parts are zero, use the axis with the larger signed
distance, choosing x on a tie. Use positive signs at the centre. The length
of the screen gradient of D is `g = hypot(a*nx + c*ny, b*nx + d*ny)`.
Pass `D/g` to `coverage`, or `(D + inset)/g` for the inset edge of a ring.
This is exact on a straight edge and a local tangent approximation on an
arc. A pure turn gives g = 1. Leave binary ancestor clips binary. Include
the half-device-pixel fringe when bounding fragments and software spans.

Test a square-cornered rectangle starting at (10.25, 8.25) with width 20
and height 16. Double x only about its top left. Compare against a direct
40 × 16 draw at the same origin and against the original 20 × 16 draw at
their shared edges, away from the corners. At (10.5, 16.5) the stretched
local distance is −0.125 and g is 0.5. The corrected coverage is 191, as
on the unscaled left edge; omitting the correction gives 159. At (18.5,
8.5) the top edge must still give 191. A single scale for both axes fails.

### Measure the turned edge separately

The [parity test](../../crates/inuit-gpu/tests/parity.rs) computes the
outer outline independently in double precision. On the M5 Pro, Metal
differed from software at 10 edge pixels and no other pixels upright,
and at 66 edge pixels and 46 others at 12°. No RGB channel differed by
more than one level. Vulkan through MoltenVK matched both frames exactly.
The x86_64 guest in QEMU matched all RGB bytes of the 12° frame.

At (46.5, 24.5) the 12° inverse maps to (37.7721, 32.4593) on the card.
The red child's top edge covers 0.9593 of the pixel in device space.
Software rounds coverage to 245 before blending: 236 × 245 / 255 rounds
to 227. Metal blends with floating coverage: 236 × 0.9593 rounds to 226.
The parent contributes another 10 red levels. The final BGR bytes are
(75, 88, 237) and (75, 88, 236). The test allows one level within half a
pixel of the outline and keeps the four-level frame limit elsewhere.

### Input and cost

Reject hits outside the viewport before mapping a pointer into a node. The
right and bottom edges are outside even if the control extends past them.
Use the same mapping for a pointer, checking each ancestor clip in its own
space before accepting a hit in reverse paint order.

At an included edge of a 2D control, one direction must lead strictly
inside the control, the viewport and every clip that touches the point.
Otherwise the shapes only touch and the search continues behind the control.
For a rounded corner use the inward normal to the arc. The inward normals
in screen space must fit in an open semicircle. Only the two extreme
directions need to be kept.

If the pointer is exactly at every transform's pivot, keep its coordinates
unchanged when checking clips, choosing a control, resolving an inline link
and [placing the caret](../../crates/inuit/tests/transforms.rs). Rounding
the composed offset can move it across a cell boundary. Opposite turns
about different pivots still translate the point. The [tap tests](../../crates/inuit-abi/tests/action_at.rs)
check adjoining links, a point shared by two clips and a valid quarter-pixel
strip that contains no pixel centre.

Map the pointer into the field before choosing a text position.
The host keeps shaped insertion points even for plain ASCII in single-line
fields. A click needs those positions to replace a selection with a caret
on a cached frame too.
The host reserves one stop per visual grapheme boundary only when the
clusters cover the entire text without gaps. Otherwise the vector grows
as stops arrive. A face without a space glyph can omit whole runs of
invisible characters. A cluster of one Unicode scalar needs no grapheme scan.
For other clusters the host counts graphemes to divide the advance.
It releases the temporary visual byte map before sorting the stops by
source byte. Only the stops stay with the frame.
The caret is ordinary group ink.
For the input method and screen reader, project all four corners of the
caret or control, clip in the corresponding ancestor spaces and report the
enclosing axis-aligned rectangle in screen coordinates. Do not use that
larger rectangle for taps.

When a rounded or transformed control needs a pixel scan, `tree_json` and
the guest control export count only complete pixels of the software target.
Live `ScreenFrames` controls count centres strictly inside the logical
viewport. At 21.75 × 14.75 device pixels this admits 22 columns and 15 rows
live, but only 21 and 14 in software. At 21.5 the last centre is outside
even if the drawable rounds up. `Frames` does not identify an arbitrary
draw callback's target. Simple boxes keep their continuous edges.

One transformed node costs one pair (128 bytes), or no additional records
if it already has opacity or blur. Expect four multiplies and four additions
per mapped point, plus the existing layer composite. Software bounds work
by the projected draw and loses the straight-row fill on turned edges.
Metal bounds fragments by the transformed quad; Vulkan can reuse the local
point across draws until the mapping changes. No second transformed image
or new mandatory scratch is needed.

Metal uses a [simpler fragment shader](../../crates/inuit-gpu/src/metal.rs#L154)
for root fills and masks when the validated scene has no effect or clip table. Those
draws have no transform, but still apply rectangular clips, rounded corners
and borders. A group renders into a layer with the general shader and uses
the composite pipeline to return to its parent. Picture runs use a separate
fragment shader with the same blend factors as their destination. This keeps
source bounds and texel conversion out of the fill and mask shaders.

The [release measurement](../../crates/inuit-gpu/tests/transform_cost.rs)
alternates the same 160 × 140 card at 0° and 12°, keeping its scaled child
in both. The upright parent needs no isolated layer. After ten warmups per
angle, the medians of 100 frames on a shared M5 Pro were:

| Time in microseconds | Upright | 12° |
| --- | ---: | ---: |
| Software paint | 83.08 | 374.94 |
| Metal GPU start to end | 78.81 | 107.13 |
| Metal submit through completion | 594.21 | 706.50 |

These include the extra group composite and exclude layout. Scheduling
varied under load: the 12° submit-to-completion samples spanned 456–6819 µs.

## Isolated groups

A group surrounds a node's own draws and its descendants, in paint order.
Hit testing takes the last eligible node in the scene's traversal, skipping
group ends. A grouped frame finishes each subtree before the next sibling;
an ungrouped frame keeps its array order and per-node cached runs.
Version 4 adds two 64-byte instructions before the existing table suffix.
The low byte of word 0 is 7 for begin, 8 for end. Begin carries the inherited
rounded clip in the high bits, kind 1 (isolated source-over) in word 1,
the viewport in words 2–5, the inherited rectangular clip in 6–9, zeros
in 10–13, integer box-blur reach in device pixels in 14 and opacity as a
finite float in [0,1] in 15. End has zero payload. Validate the entire
stream before publishing or drawing: balanced pairs, at most eight open
groups and one active blur of radius at most 64 device pixels. Unknown
kinds are unsupported; malformed streams are invalid. When lowering a
screen, omit an excessive effect and warn at its node, retaining the
content and any supported opacity. With no pairs keep versions 1–3.

Push transparent premultiplied BGRA on begin. At end approximate a Gaussian
by three box filters, each horizontal then vertical. In each step average
each channel over 2r+1 pixels, counting offscreen samples as zero, round to
nearest, then scale the final channels by opacity. Round each scaled byte,
including alpha, halves up [before blending with the parent](abi.md#isolated-groups).
For example, an opaque red group at half opacity over blue leaves 127 blue
and 128 red. Metal must pass the rounded alpha to its blend unit. Composite
once within the inherited clips. Distributing alpha to children
would darken overlaps. Skip compaction for streams with groups: a solid
child can leave the entire earlier background visible through its parent.
Like [WebRender's capture](../research/webrender.md#a-filter-can-need-clean-pixels),
the source can include clean pixels: expand the output repair by the blur
reach (3r per side) and gather the same halo again for its inputs. A full redraw is a
safe conservative repair. Backdrop blur is separate: it would read the
parent rather than the group's transparent source.

[Inauguration](../../inaug/scene/color.in) computes a fixed-point reciprocal
once per blurred group. The [software filter](../../crates/inuit-soft/src/blur.rs)
keeps four 16-bit sums and averages two channels per multiply. Adding the
radius rounds to nearest. Even at radius 64 the biased sum is at most
32,959, so rounding the reciprocal up at 23 fractional bits adds less than
1/129 to the quotient. That cannot change the integer result. The
[colour test](../../crates/inuit-core/tests/inauguration-color.rs) checks
every possible sum for each radius against integer division.

Inauguration also narrows the rows and columns after each pass. Horizontal
passes need rows up to 3r, 2r and r beyond the output because the paired
vertical pass still follows. Vertical passes need columns up to 2r, r and
then zero beyond it. Filter each retained line at its full input length so
the tile boundary never becomes a transparent edge. The [tile corner
test](../../crates/inuit-soft/tests/blur.rs) compares a partial repair with
six full-screen passes.

When both input dimensions are at most r + 1, even the window at one
edge reaches the opposite edge. `inuit-color-blur-covered` averages each
row once and then averages those results down one column. The tile is now
uniform. The last four passes scale that one pixel, still rounding after
each pass and counting transparent samples outside the viewport.

The test uses the input **including the halo**, before the output clip.
The [scene builder](../../crates/inuit-scene/src/lib.rs) gives a blur group
the screen viewport. A 32 × 31 screen at radius 32 qualifies, but the same
32 × 31 child on a 320 × 320 screen does not. Both paths reserve the same
scratch as the ordinary filter. The small screen needs 4,096 bytes for the
filter, separate from its 3,968 output bytes.

The processor reserves any descendant blur's storage first, then divides
spare bytes by the maximum open depth in the group. Above 128 pixels per
layer it paints as many complete rows as fit, splitting a row only if it
cannot fit one. Otherwise it uses a 16 × 8 stack tile. The desktop lends
up to 256 KiB extra: a 780 × 1688 sheet takes 21 bands of up to 84 rows
instead of 10,339 tile replays. On a solid row inside the clip the painter
scales one source colour and blends the whole span. A blurred
tile needs its own source and a temporary row or column for in-place
filtering. Both come from the working memory the caller lends, never the
stack. For either output strategy the maximum is 4 × (64 + 6r) × (65 + 6r)
bytes, including the line. Without transforms, cap both dimensions at
the group's outward-rounded viewport, before any inherited clip. For
width w and height h the [Inauguration helper](../../inaug/scene/color.in)
reserves 4 × (w × h + max(w, h)) bytes. The [133 × 85 radius-64
test](../../crates/inuit-soft/tests/blur.rs) needs 45,752 bytes instead of
804,608. A transform can magnify a local rectangle, so keep the full
allowance in that case. Reuse this storage across tiles and siblings.
If the required scratch does not fit, return `NO_ROOM` and the required
byte count before painting.

For output spanning more than 64 pixels, check both the whole output
and its viewport-limited input, including the 3r halo on each side.
If neither exceeds 64 + 6r on either axis and the remaining scratch fits
the input and its longest line, replay the children once. Otherwise keep
the ordinary 64 × 64 output tiles. The [clipped filter test](../../crates/inuit-soft/tests/blur.rs)
uses 27,880 bytes for a 65 × 65 output at radius 8: an 85 × 81 input and
one line of 85 pixels. It compares the result with four separate outputs.
Nested opacity groups can borrow the line or use their stack tiles;
validation forbids a second active blur.
See the [stack watermarks](abi.md#isolated-groups) for eight groups.
The scene arena pays 128 bytes per pair, not another 4 × width × height
sheet. A short arena returns `NO_ROOM` and the required byte count before
drawing. Tiling trades repeated record scans for bounded storage. Opacity
adds a blend per output pixel; six linear steps read at most 774 samples
per pixel at radius 64 before reuse of running sums. Halo overlap adds
work at tile boundaries.

`group_cost` (release, Mac, median of 100 paints after ten warmups) alternates
the two software paths and checks every output byte. With the solid span
optimization in both, wider bands halved the time for the covered screen.
The original small tiles without that optimization took 7,855 µs with the
sheet and 500 µs without in an earlier run. Compare within a run because
the Mac shares its cores with other builds.

| Companion at 780 × 1688 | No scratch µs | 256 KiB µs | Metal GPU µs |
| --- | ---: | ---: | ---: |
| Plain | 815 | 799 | 162 |
| With half-transparent full-screen sheet | 4,486 | 2,260 | 646 |

The smallest host arenas were 731,885 and 740,872 bytes
respectively, excluding the output and atlas. The 4 MiB default fits both.
A smaller arena returns `FrameError::Full` with a lower bound on the bytes
needed; a host can retry with `Host::with_room`, or an existing host can take
more room with `Host::grow_room_for` and keep its caches. The sheet's processor tile
uses 16 × 8 × 4 = 512 bytes per active group on the stack.

The 320 × 240 card in `group_cost` measured these medians over 11 paints
after three warmups, in release on the same Mac. Metal and software differed
by at most one level per colour channel. Scratch excludes the target and
shows the original full allowance before viewport sizing.

| Radius (device pixels) | Scratch bytes | Software µs | Metal GPU µs |
| ---: | ---: | ---: | ---: |
| 0 | 0 | 112 | 91 |
| 4 | 31,328 | 2,080 | 466 |
| 12 | 74,528 | 7,500 | 926 |
| 24 | 173,888 | 15,069 | 1,600 |
| 64 | 804,608 | 41,782 | 3,745 |

As in [Impeller's passes](../research/impeller.md#render-passes-and-transparency),
Metal can isolate each open layer in a 4 × width × height byte texture,
ending the pass to sample it when resuming the parent. Vulkan can keep
opacity in per-invocation accumulators and materialize filtered inputs in
device storage. Expect extra pass setup and bandwidth on Metal, extra
registers on Vulkan, and six filter passes with a reusable intermediate
surface on both. At radius zero no filter passes or halo are needed.

## The parts

Inuit is a set of small crates. The six in the first group build without the
Rust standard library, use only memory the caller owns, and never call a global
allocator. They are the parts Space runs inside its guest.

| Crate | What it holds | Without a standard library |
| --- | --- | --- |
| `inuit-core` | The arena, a JSON reader, the reader that turns View IR into a flat list of nodes with every binding resolved, and the pure functions that edit the text of a field | Yes |
| `inuit-text` | Font metrics with pair kerning, line breaking, and glyph masks made from TrueType and CFF outlines | Yes |
| `inuit-layout` | A rectangle and a clip for every node | Yes |
| `inuit-scene` | The drawing records, 64 bytes each with no pointer in them | Yes |
| `inuit-soft` | The painter that fills pixels with the processor alone | Yes |
| `inuit-anim` | Springs that keep the target of a number apart from its value on screen, in slots the caller lends | Yes |
| `inuit-crepus` | The lowering of an `.inui` file on a host, through Crepuscularity's parser | No: it needs Crepuscularity |
| `inuit` | The commands `inuit` and `inuit-companion`, and the code a host needs to make a frame | No |
| `inuit-host` | [One C call](hosted.md) to draw a template or View IR into a PNG and an element tree in memory | No |
| `inuit-image` | Reads PNG and JPEG pictures | With an allocator |
| `inuit-abi` | Seven C functions to draw, export a scene, paint records, edit text, cache a frame, describe controls and find the next control | Yes |
| `inuit-gpu` | Metal, Vulkan and opt-in desktop GLES draw the same records | No: the backends need a host driver |
| `inuit-window` | An AppKit view that draws with Metal in a host panel or a window Inuit opens | No |
| `inuit-ios` | A UIKit view that draws with Metal in a view of a program on iOS and Mac Catalyst, and a C interface to it | No |
| `inuit-android` | A screen drawn with Vulkan onto the surface of an Android program, and a C interface to it that a Kotlin view calls | No |
| `inuit-inaug` | The binding in Rust of the code of Inuit that is written in Inauguration under `inaug/`. Its build compiles the files for the target and links them when it finds Inauguration's compiler `in`; without the compiler, or with `INUIT_INAUGURATION=off`, the Rust is called and the build says so | Yes |

On macOS, `inuit-gpu` draws the records with Metal and `inuit-window` shows them
in a window. The system is called through bindings to Metal and to AppKit, and
no graphics library and no window library sits between Inuit and them.

`attach` adds a child `NSView` with its own `CAMetalLayer` and makes it first
responder. It does not replace the parent's layer, start an application loop
or install an event monitor. The same view handles mouse and text input in a
standalone window. Its bounds and the window's backing scale determine frame
size. A main-run-loop timer checks for input and size changes, and detaching
invalidates the timer and removes only the child. A frame that the screen
refuses, or that Metal does not present, is not drawn and `draw` says so:
the second is tried again on the next tick without its input being given to
the screen again.

Escape quits a standalone window by default. Rune and GPUI reserve plain
Escape for normal key dispatch while they have keyboard handlers. The window
checks registration at open and after each frame, before the next input
batch. Focus and propagation still determine which callbacks run. Removing
the last handler restores quit on the next press. Shift+Escape and Fn+Escape
still quit. A one-shot capture takes precedence, and marked text still goes
through AppKit on a routed key. Embedded views never quit the application
on Escape.

A key that gives no text of its own, such as an arrow key, Escape, Tab,
Enter, Backspace and Delete, is read from its place on the keyboard and not
from the key bindings of the program, because in a panel of another program
the system's text input can hand an arrow key back as a control character. A
control character is never taken as text. While an input method is composing,
ordinary typing goes through the system's text input, and empty marked text ends a
composition. AppKit removes the provisional text from both the immediate echo
and the next frame. A repeated clear without a replacement range leaves a new
selection alone. The field clips the caret and selection before projecting them
through ancestor transforms, so the candidate window follows the visible bar.
The view converts the caret to screen coordinates when AppKit asks, because
[moving a window](../../crates/inuit-window/tests/window/appkit.rs) need not draw a frame.
The candidate rectangle reports the caret's UTF-16 position
as a zero-length range. Without a caret, the view reports its screen bounds
and no character range. An input method is told the text, the selection and the
composition that the program reported at the last frame, counted in UTF-16
units, and a change that the system's text input makes is reflected before the
next frame. A substring query that covers half a surrogate pair returns the
whole character and its actual range. Edit positions inside a pair round down
to its start, as they do in the field. The four arrow keys are key events for the program, `up`, `down`,
`left` and `right`, in a window of Inuit's own as in a panel of another
program. Left and right also move the caret of the field that has the focus.
The focused field remembers whether arrows can use ASCII or logical order
until its text changes. It retains no visual stop map. Right-to-left letters,
Arabic numbers and direction controls still use the Unicode bidirectional
algorithm. Shift retains the anchor even when deleting a character leaves
it between a letter and its combining mark.
The view reports shortcuts before editing. It uses the lowercase character
from `charactersIgnoringModifiers` or a physical key name such as `space`,
`page-up` or `f12`. Every line of a key also carries `physical`, the same key
by its place on the keyboard with the same modifiers, as `shift+k` for the key
that a Russian layout names `к`: the places are the key codes of Apple, read as
the layout of the United States names them, and a program that keeps a shortcut
keeps that name. A key with no such name has no `physical`.
A modifier key pressed on its own or released on its own is its own event,
`{"modifier":"shift","pressed":true,"type":"modifier"}` and the same line with
`pressed` false, for the modifiers `ctrl`, `alt`, `shift`, `cmd`, `caps-lock`
and `fn`. The view reads it from `flagsChanged:`, where the flag of the key
says whether it is now held. A modifier alone is never text and does not end
a capture of a key.
Scripts and the view put held modifiers in the order
`ctrl`, `alt`, `shift`, `cmd`. Command and Control do not insert characters.
Command arrows move to an end of the field. Option still passes printable
keys to AppKit for text entry. With `INUIT_TRACE_KEYS` set, the view says each key, and
each change of the modifiers, that it is given, so that a program that holds a panel can find where a key is lost.
The view takes the release of every key and passes it
to no view above it. A program that is given an event before Inuit's view is,
because it holds the panel, hands it over with `handle`, for a key, a click
or a change of the modifiers, or with
`key_equivalent` for Command with another key.

`Frames::frame_with_repeats` receives the sorted positions of repeated inputs
in the frame. Its default forwards the original input slice to `frame`.
AppKit marks inputs produced during a repeated key down, including text.
The panel test interleaves repeated text and Tab with pointer events and
checks that neither repeat carries into the next frame. Wayland uses its
repeat timer. X11 tracks held keycodes only when the server confirms
detectable repeat, and clears them on focus loss.

At attachment, `Frames::key_capture` connects the view to the screen's
one-shot flag. Its default returns `None`. `ScreenHandle::capture_next_key`
sets the flag, and the next non-modifier key down clears it before text
interpretation, focus traversal, clipboard commands or Escape handling.
The view queues only a named key. Without a native keyboard, the screen
consumes a direct key or single typed character at frame time instead.

The keyboard of iOS and of Android counts positions in UTF-16 units.
`Frames::field` reports the field that has the focus in these units, and a
view sends `Input::Replace { range, text }` and `Input::Select { caret, anchor }`
with positions in the same units. The first puts its text in place of a range
and leaves the caret after it; the second moves the selection and changes no
text. `Fields` turns each position into a byte offset of the UTF-8 text before
the pure functions of `inuit_core::edit` run, as it does the other way round
for `Frames::field`. A position inside a character is the start of that
character. A selection that stays inside the text an input method is composing
keeps the composition, and one outside it ends the composition.
Single-line inputs scroll far enough to show the full caret. The bar can use
either side's padding before the text moves. If negative letter spacing puts
the pen past the left edge, the text, selection and marked range move right
together until the bar reaches that edge.
When a multiline row fills the field, only the bar moves inside the edge.
The line breaks and the other rows stay in place. Vertical scrolling moves
both edges of the caret with the row before rounding to device pixels, so
the caret and preedit underline share the same bottom edge.

A frame applies its inputs when it is drawn. The keyboard of a phone asks for
the text of a field as soon as it has given new text, so a view that cannot
wait calls `ScreenFrames::apply` with one input and reads `Frames::field`
after it. The input edits the field of the screen at once and is not kept for
the next frame. `needs_frame` stays true until a frame is drawn, and the
change reaches the program's callback as it does from a frame. An input that
needs the layout of the drawn screen, such as a tap or a scroll, is refused.

A rectangle with a border keeps its fill on every backend: the shader fills
the inside of the border with the fill colour and the border itself with the
border colour, and the parity test draws a bordered box.

`border-dashed` keeps the fill separate. The scene emits up to four disjoint
mask blits over it, using the same pages as paths. The clipped caps include
the corners; only the side strips need storage between them. Coverage costs
one byte per sampled pixel, at most the pixel-aligned clipped box, from caller
scratch. A short arena returns `Full`. Rust lends each strip to
`inaug/layout/fit.in` in one call, with twelve work words on the stack.
Inauguration assigns pixels to edges and corners and fits two widths
of ink followed by a variable gap, restarting each square side with ink or
continuing clockwise around rounded corners. Equal radii let the rasterizer
skip empty spans between the inner and outer scanline intersections. On
complete, grid-aligned caps with equal widths, mirrored samples share a
distance and a reduced angle but keep separate phases. `border-solid` restores the
ordinary ring. Neither class sets a width.

`ScreenFrames` lowers the template once. Its `ScreenHandle` compares data
bytes before parsing, and queues a changed object for the next frame. The
view checks `Frames::needs_frame` even when no input arrived. Callbacks can
therefore update data without borrowing the renderer during drawing. A host
that echoes a field's confirmed text keeps its selection and composition.
The preview belongs to the drawn frame. On blur, Tab or activation of another
editor, only confirmed text goes back into the binding. A second editor of
that binding starts from the confirmed value even if the frame still shows
the preview. [Composition tests](../../crates/inuit/tests/composition_tap.rs)
cover these transitions and commits arriving before or after blur.
The callback and headless script share the change, tap and command lines.

`ScreenFrames::replace_ir` validates the data object and lowers the new View IR
before retiring the old document. Layout and painting wait for the next frame.
The window keeps its host, font caches, callbacks and native key capture cell.
Replacement cancels pending input and capture, resets focus and pointer state,
and retires reader keys even when the new controls have identical paths.
Obtain a new `ScreenHandle` after replacement. For a label edit, use `set_data`
on the current handle to keep focus and retained layout.

`set_data` skips identical bytes and validates each new object before replacing
the queued update. Once a frame has consumed the previous object, the next
update reuses its byte buffer and requests only the space needed for growth.
Like the tree buffers, it trims capacity at 16 KiB or more when less than a
quarter is in use. Replacing a still-pending object takes a fresh buffer.

With Inauguration and retained bindings, two edits at the same byte can
identify a plain string in an object of up to 256 KiB. Before parsing the
object again to locate that string, Inauguration checks a prefix of up to
64 bytes and looks ahead at most 64 bytes from the edit. It skips the
search if the edit precedes the first colon or the scan identifies a key
or an escape. An inconclusive scan still runs the search. On later edits the
host checks the unchanged prefix and suffix and validates the replacement
before updating that string by JSON pointer. Escapes, changes outside the
string and a second update before the frame require a full parse.

The caller and the compact frame can order their keys differently. The host
locates the edited string in each and keeps a second byte range only if the
JSON pointers agree. The next plain edit can copy the rest of the presented
frame's JSON without serializing every row. Focus, pointer state, caller
overrides under `inuit` or a pending update rule out this shortcut.

### What a live screen keeps

`ScreenFrames` owns one previous frame's layout inputs, glyph positions and
record runs. When only scroll offsets change, the host can reuse bindings
from the hit test before it publishes the controls. Direct text edits still
require a presented frame. The host compares resolved nodes by position, including their
child ranges, styles, scroll offsets and text. A changed node invalidates its
ancestors so they can redistribute space. An image always takes this path:
its dimensions and page can change under the same name. A change in node
count, viewport or scale, or an error building a frame, clears the cache.

On a full read the host tracks one escaped string value covering the first
changed byte of the serialized model. Without a comparable previous model
it learns a value only if there is just one escaped string. Capture matches
the decoded slice by address and length, never by content. A repeated edit
must preserve the prefix, suffix and encoded length. The JSON reader decodes
one complete quoted string into scratch for all its uses. Switching escaped
values, changing encoded length or editing an escaped row key needs a full
read. The caller's JSON still goes through the ordinary update parser.

A `Host` owns the arena its frames lay out in and the bytes of the fonts it is
given, and gives both back when it is dropped. Its default arena is 4 MiB.
The number of rows that fit depends on their contents and layout.
`Host::with_room` makes one with more, and `Host::grow_room_for` gives an
existing host more. The faces of its fonts borrow
those bytes for as long as the host lives. A host made with
`BorrowedHost::from_font` borrows its fonts instead, as the hosted C interface
does for one call.

The live host stores each previous placement separately from its glyphs
and cells. `layout_cached_by` asks for a node by index when layout needs
it, so the host can lend those buffers without first assembling a second
tree. A partial snapshot invalidates the memo before any lookup.

`inuit_layout::layout_cached` borrows a `Memo` per node. A stack can ask for
an unchanged child's size under several constraints. The memo keeps the last
four distinct probes and the longest word needed to decide row breaks. Each
miss updates those same four slots during layout. Only nodes without a memo
need a probe table in scratch. Final placement also checks the origin and inherited
clip. When these match, the engine copies the subtree's layout and warnings
in placement order. When a row moves, its text can still use the same glyphs
at the same line width. Moving the caret keeps the field's measurements.

Within one stack or wrapped line, the available cross-axis room stays
fixed. The next child can reuse the last size offer when its requested
size, stretch and margins match. Each child applies its own minimum and
maximum after this lookup. No offer survives a line or stack change.

A layout that has no memo between frames, as `Host::frame` has, keeps two
things for the length of one pass. Each node keeps the last four sizes
measured for it under different pairs of constraints. Wrapping text keeps
up to four layouts for different widths. Single-line inputs always measure
at infinite width, so later probes reuse the layout on the node. On a 64-bit
Mac, [128 mixed fields](../../crates/inuit-layout/tests/audit_space_wrap.rs)
used 189,728 bytes of layout scratch instead of 218,400. A stack asks for a child under
one pair of constraints and then under another, and asks for a text at its own
width and again at the room the stack has. With one entry each, the stacks
around a row of the companion screen measured its text 24 times in a frame;
with four, twice. A measurement asks for the size of a stack, or of a row that
wraps, only, so it returns before the pass that places its children: each
child was measured at its final size in the pass before, and is placed once,
where the stack is placed for real. The engine lends a node from the screen instead of
copying it. A node is 416 bytes and a stack asks for each of its children
several times; a frame of a list of 320 rows asked 69,000 times.

When measuring a column, the stack calculates remaining height only for
children that fill it or scroll. Other children measure at content height,
but their heights still count against the room left for later siblings.

A host keeps what it measured of the texts of a screen from one frame to the
next. Shaping a text costs more than laying out everything else around it: on
the Mac of 2026-12-22 the shortest time to shape a text of nine characters was
4.6 µs, to break its lines from that shaping 0.33 µs, and to shape a paragraph
of 5032 characters 708 µs. A host keeps the shaping of each text for its font
size, weight and family, and the lines of that text for each of the last four
rooms it was measured at. A text measured again for a room it was laid out for
is copied into the frame, and one measured for a new room is only broken into
lines. `inuit-text` gives the two stages apart for this: `inuit_text::shape`
and `inuit_text::shaping::layout_runs`. A new font or fallback makes the host
forget every shaping, because a shaping is right only for the faces it was
made with. For printable ASCII without fallback faces, the host gives HarfRust
one left-to-right run. It skips script and direction segmentation but still
shapes kerning and ligatures. Each face keeps the first left-to-right Latin
plan for its own variation coordinates. A second slot holds the first other
plan. HarfRust checks the script, direction, language, features and variation
selection before reuse. A miss builds a temporary plan without evicting either.
Plain single-line ASCII fields use the same runs for insertion
points and layout. Every ASCII byte boundary is a visual stop unless a
carriage return and newline form one grapheme. Fields with carriage returns
or non-ASCII text use the Unicode boundary and direction tables.
In a single-line guest field, a byte offset between `e` and a combining
acute accent places the caret before `é`. A nonempty selection touching
either part highlights the whole glyph. Composition underlines round each
edge to the same pixel as the selection, even without a cell map.
When a Latin letter carries several accents beside Hebrew text, the guest
moves their ink together and keeps one caret stop for the cluster. A font
can assign a full cell to a combining accent. For U+0300–036F the plain
shaper gives marks identified by the font's GDEF table zero advance, as
the [monospaced comparison](../../crates/inuit-abi/tests/rtl_marks.rs) checks.
The [field tests](../../crates/inuit-abi/tests/field.rs)
compare both fresh and cached pixels with the shaped host.
Each frame still builds its own map for clicks and caret
placement. When a label or field changes text or style, or disappears, the
host drops its old shaping even when the whole screen was rebound.
Unchanged rows still own their laid-out glyphs. The host stores one offset
and node index per use of a bound string, in screen order. A direct edit
checks this list for every use of the changed value, skipping literals and
containers without bindings. An identical redraw reuses the last binding
offsets without looking for an edit. When loop scopes
show a second iteration, the host indexes shared template class lists
during capture and rebuilds each list once on a direct edit. Keys, paths
and events remain separate for every row. An authored id, whether written
literally or with JSON escapes, borrows the end of its own path before and
after a rebind. Loop item addresses stay separate.

The host stores layout and paint inputs in the same node layout the next
frame uses. It clears all borrowed fields before saving. A rebind copies
the nodes into scratch in one pass, then fills in text, classes, keys, paths,
events and scroll offsets from the current frame. This uses more space per
saved node on the host heap, but no extra nodes in scratch.

A rebind skips grouping, so its scratch budget includes the four temporary
index arrays. Capture never reserves space at the expense of the current
layout. If a cached
frame runs out of room, the host discards the partial cache and tries the
same context once with the full reader before delivering input. If that
also fails, the caller gets the error. This bound does not include host heap.

During one full read the host keeps four recent loop styles on the stack.
Only the same View IR field slice and node kind can share a result. A size
binding, a style override or a warning rules out sharing. Each row still
inherits its own text properties and resolves its own pressed fill, labels,
actions and reader identity. No style entry survives a data update or retry.

For a numeric `inuit.scroll` map, the live host can reuse lowering.
It checks the decoded template root
once for any mention of `inuit`, and rejects other interaction state except
an empty fields map. The host records the byte range of that top-level
state while writing the context once. The viewport and the bytes on both
sides of the range must match. The host restores every row scope and applies
the new offsets at the current scale. Only after a successful scroll rebind
with the same node count can the host skip the other layout input checks
for nodes whose scroll offset is unchanged. A changed offset invalidates
the scroll or list node and its ancestors. Placement still checks each
moved row’s origin and clip before reusing absolute draw records.
Only direct text edits keep a table of source offsets. Both caches store
node names and class spans as [32-bit ranges](../../crates/inuit/src/bindings.rs)
and skip capture if the reader used more than 4,294,967,295 scratch bytes.

The texts, the shapings and their lines take at most eight megabytes
in a host, with one entry more; when they would take more, the host forgets
every shaping. The guest keeps no such cache, since it has no memory of its own
to keep one in; its cache retains whole layouts, as
[guest-cache.md](guest-cache.md) describes.

The reader of View IR puts the children of every node next to each other in
one pass over the nodes. A search for the children of each node made the time
grow with the square of the rows of a long list.

`inuit_scene::build_cached` copies unchanged runs in screen order without
asking the atlas for their masks. The screen has one font set and its atlas
only appends masks. The backend still receives a complete scene. Comparing
nodes and copying output therefore still cost time proportional to the screen.
No pointer into scratch survives a frame. `Host::frame` still does a full
layout, as does the guest on a changed frame. The guest's separate cache
retains measurements and masks as described in [guest-cache.md](guest-cache.md).

For an unchanged viewport, placement and clip, the host reserves the saved
number of visible rectangles and glyphs before copying them. It refreshes
rounded clip indices because an earlier sibling can change the clip table.
Pictures, gradients and shadows still resolve their page or effect indices
in the new frame. Scrolling or resizing invalidates affected runs.

### What Metal redraws

Metal keeps the last completed picture in a texture and compares its records
with the next scene. It rounds the old and new clipped bounds out to pixels,
including the half-pixel edge of a rectangle. For each damaged rectangle a
scissor confines both the clear to transparent black and the replay of all
intersecting records in scene order. A fresh or resized texture, an uncertain
previous frame, changed pages or more than 16 regions require a full draw.
Even when nothing changes, one unblended image quad copies the picture to the
new drawable. The layer's framebuffer-only textures cannot take a blit.

For pages without an atlas mark, Metal compares a hash of the page bytes
and the dimensions. It reads complete eight-byte words directly and pads
only a final partial word. A pixel edit can invalidate the texture even
when the draw records have not changed.

A frame drawn whole is cleared to the colour of its first record when that
record paints the whole target in one plain colour: a rectangle with square
corners, no border and a colour that is not translucent, covering the whole
target inside its clip. That record is then not drawn. The pixels are the same,
and the graphics processor handles every tile once less. On the companion
screen, which has a white page for its first record, this took the time of the
graphics processor from 307 to 140 microseconds.

### Keyboard focus

Tab and Shift+Tab walk enabled buttons, inputs and inline link groups in
opposite directions. The walk skips disabled subtrees. Scripts advance from
the first matching control path. Live screens advance from the selected node,
even when explicit ids repeat. The walk remembers the first stop for wraparound or
a missing path, so memory depends on tree depth, not the number of controls.
`ScreenHandle::focus_next` queues the same steps against the last drawn
screen. The field keeps its text when focus leaves it, but loses its caret.
A live screen resolves the published reader identity before handling input.
A keyed row can move without losing its keyboard ring or marked text. Its
editor writes to the new address. Outside a list the path and button event or
input binding must identify one control before and after the change. A missing,
disabled or ambiguous target loses focus. `inuit.focusNode` selects the stop
in reading order so only that node takes the focus style and caret.
The reader ignores surrounding whitespace when it builds the write address,
just as it does when reading the value. This applies to [nested loops](../../crates/inuit/tests/editing.rs)
and their fields. Each trailing `iter()` preserves item positions, so
`groups.iter() .iter()` still writes the second item to `groups[1]`.
On an existing array `unwrap_or_default()` also preserves the model path.
The field writes to that array, and a retained reader action follows the
same keyed row after a reorder. Display keys still use the template spelling.
Each `enumerate()` wraps a row in an index and its value. Inside a loop over
`rows.iter().enumerate()`, `row.1.label` and `row[1].label` edit the original
label. Neither `row.0` nor the pair has a write address. The reader stops at
`lines()` because a generated line has no corresponding item in the model.
The host reveals the target and its outline by index. `inuit.focus` maps
the keyboard target's full path to its resolved `focus:` style, or `{}`.
The reader applies that style after hover and before press. The scene draws
a transparent rectangle with a 1.5-point `#3b82f6` border before the control,
expanding its bounds and corner radii by that width. A click clears the
outline even when the field keeps its caret and `inuit.focusPath`.

### Accessibility

Inuit keeps `label` separate from a button's explicit children. When a button
has no children, it displays the label as text, as in Crepuscularity. A mesh
uses the label only as its accessible name.
The core borrows a label or placeholder from the template or bound data.
The host walks child ranges in reading order, joining nonempty text with a
space for a button without a label. A control with no name uses its key.
`inuit.focusPath` and `inuit.pressPath` identify controls independently of
the style overrides. A placeholder never counts as an input's value.

`tree_json` reports `path`, `key`, `role`, `name` (also `label` for existing
readers), `rect`, `focused`, `disabled` and `pressed` in `accessibility`.
Inputs also report `value`. Rectangles are `[x, y, width, height]` in points
from the top left. `Frames::accessibility` gives a bridge the last frame's
buttons, inputs and texts. Its default is empty. A wrapper must forward this method.
AppKit receives a new element per control with the frame in the parent's
bottom-left coordinates. Its press action borrows the frame's action weakly.
The views on iOS and Android keep one element per control across frames, and
leave out a text inside a button or an input, whose name the control joins.
`docs/design/phones.md` says what each does.
`ScreenHandle::activate` resolves the key or full path on the next frame,
ignores disabled and missing controls and uses the pointer's event format.
If layout runs out of room during a reorder, the next frame resolves
keyboard focus against the last published reader actions. Enter follows
the original button or activates nothing if that row disappeared.
Inside a keyed row, [focus and retained actions](../../crates/inuit/tests/accessibility.rs)
follow an inline link by its key, spoken name and event. Siblings can share
a path, even across [paragraphs with the same explicit id](../../crates/inuit/tests/links.rs).
After each data change the reader resolves the original action by template
location and item keys. Outside a loop the template has no item keys.
Tab, scroll reveal and Enter use the current text node and the end of the
anchor's UTF-8 span. For the underline, `linkNode` names that node in reading
order before siblings are grouped, and `linkEnd` selects the anchor. Older
contexts without either selector still highlight every matching path.
A path-only activation with multiple matches does nothing.
An ambiguous non-row action cannot be saved for a later press. Tab can
still select either anchor within the current text.
If anchors share path, spoken name and event in one text or across paragraphs
outside loops, the reader distinguishes them by position. A data change
clears focus and retires their actions if either text has that ambiguity.
Width alone can also retire keys: if an adaptive rule hides one of two
identical links, the remaining link gets a new key. Showing both again
gives each a fresh key. Rewrapping the same links keeps their keys.
Adjacent styled runs of one anchor still count as one link.

Every node of a screen has a key and a path of its own. A node with an `id`
has it for its key. An unnamed child takes its position among its siblings
as its key. The reader writes `screen/#1` once and borrows `#1` from the end
of that path. The only child of a `forEach` body takes the name
of the item of its turn, as `rows[1]` is. Even through a conditional, a lone
unnamed child can borrow that turn's model address instead of writing the
same key twice in scratch. The address must use brackets for the position
and name the same list as the display key. In [nested arrays](../../crates/inuit/tests/paths.rs),
`rows[0][1]` names the control and `rows[0].1` names the value it edits.
When the body has several children,
each is named from the item and its own place, as `rows[1].#0` is. A
conditional leaves its children where it stood, and each takes the name of a
direct child at its place in the branch. When a sibling has that name, or the
child of an earlier conditional took it, the child takes the name of the
conditional's own place, a dot and its own: `#1.#0` is the first child of a
conditional that is the second child of its parent. A conditional under
another one keeps the name chosen for it, and the names it gives its children
start from that name, as `#1.#0.#0` does. A loop that is read in the
body of another loop lands under a parent that every turn of the outer loop
shares, so its items are named from where its list lies in the context, as
`groups[1].tags[0]` is, or from the item of the outer loop when the list is the
context's own. If two rows display the same middle list, the next loop keeps
the outer row in its focus path. For example, `rows[1].groups[0].tags[0]`
and `rows[0].groups[0].tags[0]` both edit `groups[0].tags[0]` but take focus
separately. A path joins the keys from the root with `/`.

### Pointer input

The view tracks its visible rectangle and passes pointer locations in device
pixels and wheel motion in points. `ScreenFrames` owns offsets and hover state.
It writes offsets in points under `inuit.scroll` and style overrides under
`inuit.hover`, both by full path because sibling groups reuse local keys.
Wheel and finger deltas start at the displayed, clamped offset, including
one supplied in the context. A live offset overrides only its own path,
and replacing the document resets it. Scrolling or revealing a row back
to the top overrides a positive context offset until that seed goes away
or becomes zero. If layout alone clamps a positive offset to zero, the
context applies again when the content can scroll.
Layout clamps each offset to the excess content size, translates children
and keeps the clip fixed. A [grid](../../crates/inuit-layout/src/grid.rs)
uses the scroll axis, independent of cell placement order. It subtracts
padding from the constrained viewport before computing the scroll limit.
With `overflowHidden`, ordinary and wrapping stacks clip their children to the
final box after minimum and maximum sizes apply, on first placement and replay.
Stacks apply those limits to fixed sizes before distributing space, so alignment,
line breaks and the next sibling use the same dimensions as painting and hits.
`scroll_into_view` looks up the row by key and
moves its scroll ancestors just enough to show it.

Crepuscularity Native 0.7 preserves `hover:` utilities in `style.classes`
but skips their effects. The host walks from the hit node to the nearest
ancestor with hover utilities, strips the prefix and asks Crepuscularity
to resolve the remaining classes once per combination. The reader applies
that style before text inheritance. A press captures the hit control's event,
full path and reader ID when available. `active:` uses the same cache and `inuit.pressed` by
path, after hover and focus. Without that override [Inauguration](../../inaug/scene/color.in)
darkens the background of the control at `inuit.pressPath` by 12%, keeping
its alpha. The [colour test](../../crates/inuit-core/tests/inauguration-color.rs)
checks each channel at every opacity.
For a missing or transparent background it darkens the hover fill instead,
or uses 15% black when both are clear. The GPUI binding enables `gpui-press`
and identifies its documents with `producer: "inuit-gpui"`. Only buttons in
those documents skip this default fill. They keep their pressed state and
the styles resolved from hover, focus and active rules.
A drag off the control, an exit or a
different event at the same path cancels the press. A live screen checks the
target again after a list update, even with a stationary pointer. A replacement
row with a different reader ID cannot inherit a press at the same path with
the same event. Only a matching release emits a tap.

A wheel is a pointer that stays where it is, so the row under it is hovered
while it scrolls. A finger is not: `Input::FingerScroll` moves the offsets of
the same scrollable nodes and leaves no row hovered. It clears the pointer
position, which ends any press the finger began, and the pointer remembers
that a finger scrolled until a pointer reports a position again, so the
release that follows hovers nothing. A press and release that do not scroll
hover the row they touch, and `Input::Hover(None)` clears it.

Native 0.7 rejects `disabled` bindings. Inuit keeps `disabled` as a boolean
or a condition evaluated in the current item scope. The reader uses
`inuit.disabled` by path instead of hover and press for disabled controls.
Without an override it uses `disabledStyle`, resolved from `disabled:` by
the template's class cache so a single headless frame works too. The IR
keeps the handler and binding. The resolved node exposes neither an event
nor an editable binding while disabled, but still displays its value.

`ScreenFrames` also checks every ancestor before it opens or keeps an
editor. Hiding the field or disabling it or its parent drops keyboard focus
and discards unconfirmed composition before the frame processes input.
A resize keeps confirmed text. When the application replaces the data,
its value wins. Showing or enabling the field again does not restore focus.
If layout fails after a focus change, the last visible editor keeps the text,
selection and composition from its last departure in the batch, even if
focus left and returned several times. Tapping the same field
does not freeze an earlier value. An edit before retry goes to that editor.
The host cannot retract callbacks it already delivered for the refused frame.

Retrying an unrelated data change keeps the edit even if layout failed
before the editor saw the new data. Once the frame finds the same control,
it checks the model against the text confirmed at the first refusal. A new
update from `set_data` compares against the latest confirmation instead.

### The guest interface

A guest calls the core through `inuit-abi`. The crate `inuit-payload` packs it
as one static library, and `scripts/inuit-payload.sh` turns that into a flat
payload with a manifest. The payload needs nothing from outside: it has no
undefined symbol. It is not free of relocations, though. Rust keeps tables of
pointers in its data. The manifest gives each build's entry offsets and the
count of words to set to the payload's base address plus an addend. It names
a file of pairs for the packager to apply where the payload is bound.
Before replacing a good build, Inuit checks that each fixup names no symbol,
targets a distinct aligned eight-byte word inside the payload and points
back into the image after relocation. Space checks the pairs again on load.
After that every byte of the payload can be read-only: the manifest of the
payload built on 2026-12-21 counts no byte that is written at run time.

Ten functions form the interface of a guest, and [`abi.md`](abi.md) publishes
it: the version, the size and the place of every field, the stack a guest must
lend, and the working memory the screens need. One of them, `inuit_render`, takes
a structure in the layout of a C structure: the View IR and the JSON object that
binds it, the size of the screen and its scale, a font file and the face to draw
with, the working memory, and the pixels with their stride. It reads the screen,
lays it out, draws it with the processor and fills the pixels. It returns a code
and a report that names the node it refused, or how much working memory it
needed. Glyph masks are kept in the working memory, one page for each.

A second function, `inuit_edit`, changes the text of one field as the keyboard
would: it puts text in place of a selection, removes a character, moves the caret
or selects everything. It takes the text, the caret and the anchor of the
selection, and writes the new text into a buffer the caller owns, which is also
the working memory of the edit. A buffer too small is reported with the room
needed, as a full arena is. A text and an inserted text whose lengths together
are too long for that room to be named are refused as invalid, before either
is read. A guest keeps the state of its fields itself, edits
them with this function, and puts the state into the context before it calls
`inuit_render` again. The request of `inuit_render` did not change.

`inuit_action_at` shares the host's front-to-back hit test and inline cell
lookup. It returns the resolved action without changing the control list,
focus or pixels. [The guest](abi.md#tap-actions) decides whether to dispatch it.

`inuit_controls` and `inuit_focus_next` share the render layout and stop
before building the scene. Both walk child ranges in document order and
climb parent links without recursion. The guest owns window focus, keyboard
shortcuts and action dispatch. A step at the end of a subtree returns
unhandled, even when another control exists outside that subtree.

Space reads the offset of each entry from the manifest that
`scripts/inuit_payload.py` writes, so a function may have another name inside
the image. When the build finds Inauguration's compiler, the payload holds the
code of `inaug/` that Inuit draws through, and the manifest names the files.
Without the compiler, and with `INUIT_INAUGURATION=off`, the payload is built
from the Rust alone and the manifest says so. The script checks every rule of
the payload before it writes the payload, its fixups and the manifest.
Inauguration names its functions with hyphens, so an entry written
in Inauguration is `inuit-edit-entry` in the image, and the manifest gives it
the name the guest knows, `inuit_edit`. When the image holds both names, the
manifest gives the offset of `inuit_edit`. The manifest also names the files
of `inaug/` in the payload and counts the functions their objects define,
which the script checks against the image.

The payload script disables the Rust compiler wrapper for this build.
On a warm Mac build, sccache returned a static library with the previous
`edit.o` even though `inuit-inaug` contained the new object. A symbol check
caught the missing `edit-grapheme-floor` but cannot detect changed code
under an unchanged name. Cargo still reuses its own up-to-date outputs.

The [linker map](../../scripts/inuit-payload.map) makes Rust's mangled names
local to the intermediate ELF image. Otherwise the shared linker exports
unused Rust functions and keeps their code and data alive. `--gc-sections`
can then discard unreachable sections. The map also keeps hyphenated
Inauguration names out of the dynamic symbol table. The build reads each
native archive and passes its definitions to the linker as `--undefined`
roots. This keeps even uncalled functions such as `inuit-clock-confirm`.
The checker still verifies every definition in the regular symbol table
and all ten guest entries. Always take offsets and fixups from the matching build.

Space lends the renderer decoded pixels. Its build therefore leaves the PNG
and SVG archives out of those roots. On Mac with Rust 1.98.1 the flat image
fell from 1,361,152 bytes at `3cefefcd` to 1,335,424, retaining 1,199 fixups
and all ten entries. On Linux the Space packer at `1e98984e` produced a
342-page boot record instead of 348. A [freestanding picture reader](inauguration.md#embedded-pictures)
still links both libraries through `inuit-image`.

The intermediate ELF is for the flat packager only. The linker uses 64-byte
boundaries instead of reserving a 4 KiB page between loadable parts. Space
still rounds the whole relocated image to 4 KiB before adding its font.
Relinking the same `8652383` archive on Mac with Rust 1.98.1 took the flat
image from 1,122,304 to 1,111,296 bytes and Space's boot record from
1,183,744 to 1,175,552 bytes. Both builds kept 885 fixups and 236 native
functions. This saves two boot pages, not renderer scratch memory.

Relinking the same `a552903` archive on Mac with Rust 1.98.1 reduced the
flat image from 1,126,400 to 1,114,112 bytes. Both links kept 232 native
functions, 862 fixups and the same number of code bytes. The savings come
from dynamic symbol names, lookup tables and page alignment.

Linking the same `3f15d2e` release archive on the Mac with Rust 1.98.1 and
Inauguration required gave these sizes in bytes. The measurements include
all 225 Inauguration functions. They measure the guest files, not process RSS.

| Link options | Flat image | Fixup table |
| --- | ---: | ---: |
| Original | 1,840,176 | 30,400 |
| Discard unreachable sections only | 1,653,808 | 29,920 |
| Local Rust names only | 1,711,216 | 30,400 |
| Both | 1,077,248 | 12,864 |

## The rules of the core

A guest that draws the same surface again and again can keep what a later
frame needs in a cache the caller owns; [`guest-cache.md`](guest-cache.md) says
how, and how only what changed is painted again.

Space's guest has no operating system, no allocator of its own, and no graphics
processor. The core keeps five rules for it.

- **The caller owns the memory.** Every call takes a [`Scratch`], an arena over a
  byte slice the caller provides. A call that runs out of room returns
  `Full { needed }`, which says how many bytes the arena needed at that moment.
  The caller retries with a larger slice.
- **Nothing is allocated behind the caller's back.** The five crates do not
  link a global allocator. Built for `x86_64-unknown-none`, they ask only for
  the processor's floating-point routines, `memcpy` and `memcmp`, all of which
  the compiler's own library provides.
- **Nothing unwinds.** The core returns an error for every condition it can
  meet, and names what it refused: a node of a kind it does not draw, an
  expression that is not a plain name, a field it cannot read.
- **The records hold no pointers.** A drawing record is 16 words of 32 bits in
  the layout of a C structure, so a guest written in another language can read
  it.
- **Pixels go where the caller says.** The painter writes into a byte slice with
  a stride the caller gives. A pixel is four bytes, blue, green, red and an
  unused one: the order a virtio-gpu scanout and a Metal texture of `B8G8R8X8`
  both expect.

### Variable type uses one instance for metrics and ink

Each text and inline run inherits weight, width, slant, optical size, italic
and tracking independently. Only tracking scales with the display.
Buttons resolve the surrounding font size, family, weight and colour before
computing relative line height. A View IR `label` or `labelParts` therefore
uses the same type as a text child, while keeping native label centring.
[Inauguration](../../inaug/layout/layout.in#L215) rounds width, optical size
and slant to signed 16.16 before checking limits. Width and optical size
must stay positive. Slant must stay strictly between −90° and 90°.
The [guest comparison](../../crates/inuit-abi/tests/inauguration-layout-guest.rs)
checks half ties and adjacent doubles against Rust. The host
passes the outline reader's normalized coordinates to HarfRust. Face and mask
keys distinguish coordinates, and the line cache distinguishes tracking.
For Latin accents and Hebrew field marks, the parser resolves each anchor
at the selected font coordinates. [Inauguration](../../inaug/layout/layout.in#L204)
aligns the anchors in device pixels, reversing the font's vertical axis.
Stacked marks use the previous mark's origin when the font provides an anchor.
Spacing belongs between clusters: wrapping, selection and caret placement
must agree on the last advance. See the [type tests](../../crates/inuit/tests/typography.rs).

The hosted atlas enables `ttf-parser/gvar-alloc` for outlines with more than
32 variation tuples, including Roboto Flex. The freestanding build keeps
the allocation-free parser and its 32-tuple limit. Use a smaller variable
font or a static instance there. It maps characters directly rather than
running the host shaper.

### Overlapping siblings share one origin

Unlike the signed margins of a Crepus row or column, the left and top
offsets of a child in Inuit's `zstack` must be nonnegative. `zstack` lowers
to a stack with `axis: "overlay"`. The reader requires fixed width and
height. Placement uses the padded origin plus each child's margins
without advancing a cursor. The enclosing scroll moves the origin and its clip
together. No offscreen surface or new draw record is needed.

Storage keeps siblings together, so a flat walk could paint the first button's
image over the second button. On screens with overlays, isolated groups or negative margins,
layout records the tree walk in caller scratch (one `u32` per node). The scene
walk finishes each sibling's subtree in that order. Hit testing reads the
indices backwards. These screens skip per-node draw reuse because record runs
no longer follow storage order. [Overlay tests](../../crates/inuit/tests/overlay.rs)
check pixels and taps on both sides of a clip and after scrolling.

### Grid tracks and placement

Crepuscularity's native `style.rs` skips grid but keeps `style.classes`.
The guest and desktop read those same ordered classes. As in the Crepus
runtime's `styler.rs`, `grid-cols-N` and `grid-rows-N` name equal flexible
tracks. `col-` and `row-` take `span-N`, `span-full`, `start` and `end`
with signed line numbers or `auto`. Negative lines count from the explicit
grid's end. A span includes the gaps inside it. In a bracketed list like
`grid-cols-[80px_auto_2fr_1fr]`, fixed tracks scale once, auto tracks take
content and the fractions share the remainder. An auto track counts a child's
fixed size after applying its minimum and maximum, then adds the margins.
An axis made entirely of pixel tracks still measures children for text layout
but skips summing each child's span. Implicit tracks count as auto tracks.
Auto tracks grow in order of increasing span length. Children of the same
span length see the same starting sizes. Each auto track takes the largest
increase requested for it in that group, even where the children overlap.
On a content-sized axis, spans without fractions grow the auto tracks before
spans with fractions claim the remaining space, regardless of child order.
An intrinsic grid distributes its minimum inside borders and padding before
measuring wrapped text. The same rule applies to rows after measuring text.
When a grid's minimum exceeds its maximum on an axis, the minimum sets
the box size. The tracks share that size less borders and padding.
Fraction weights and shares use double precision until the track size is
known, so large proportional weights do not overflow the available space.
Lists use underscores for spaces. Named lines, `repeat()` and `minmax()`
are outside this subset.

For each grid probe or placement, layout borrows 16 bytes per child for two
half-open line ranges and 8 bytes per column and row for position and size,
plus alignment and the usual child measurements. Numeric templates with at
least 128 tracks, at least 16 tracks per child and no implicit tracks on that
axis borrow 8 bytes per group of up to 64 tracks instead. Layout replays the
same additions from each saved offset so fractional positions round identically.
At the same density, axes with implicit tracks store one 8-byte track per
run of identical contributions. A list template uses this path only if it
covers at most one eighth of the axis. The run table borrows four bytes per
boundary slot: four for the axis and template ends, three per child (start,
last track and end), and one per listed track. Layout repeats additions in
track order so even the last track of a long span keeps its rounded offset.
When an axis has auto tracks
and several different multi-track span lengths, layout sorts a four-byte
index per spanning child by length and source position. The axes reuse that
table when it fits. A length with just one child updates its tracks directly;
other groups apply growth over the covered ranges or the whole axis, whichever
takes fewer visits. This avoids rescanning every child and track for each
distinct length. It checks occupied ranges
instead of allocating a row-by-column bitmap. Definite cells reserve space
first, then cells tied to rows, then a forward cursor fills holes ahead of
it in row order. When all fixed row ranges overlap and the row-locked cells
use at most two widths besides one, Inauguration remembers openings for
single cells and a cursor per wider span. Otherwise the Rust search resumes
from either of the last two placements on identical rows when the new cell
is at least as wide. Narrower cells revisit gaps. One 64-bit word marks
blocked starting columns, so the search can skip a whole window without
rescanning every reservation for each column. It revisits skipped ranges
when later cells close the gap.
When a search from the left finds no opening, it resumes at the first row
where one of the blocking cells ends. Extra tracks size to content. Layout resolves columns before
measuring wrapped text for row heights. Within a layout pass, the next grid
can reuse the last completed grid's area, column and row tables. Each table
grows only when too short. Nested grids borrow separate tables while their
parent still uses its own. No probe rewinds the caller's `Scratch`, which
also holds cached glyphs. A short buffer returns `Full { needed }`.

For [200 cells in 12 columns](../../crates/inuit/tests/grid.rs) at 600 × 400, measurement and placement share 3,432 bytes of tables. Before reuse, the freestanding x86_64 release payload under Rosetta used 479,528 scratch bytes for the whole uncached `inuit_export_scene` call and took 527 µs (median of five 301-call medians, range 501–557 µs, all 200 rectangles checked each time).

## One interface over Metal, Vulkan and the processor

Every visible thing becomes one `DrawRecord`. There are four drawing operations.

- A rectangle has a fill, a border and a corner radius for each corner.
- A blit copies a glyph's mask out of a page of masks and colours it.
- A picture is copied out of a page of pixels into a rectangle, and its corners
  are rounded.
- An effect fills a rectangle from a numbered entry in a table. It uses the
  rectangle's clip, four corner radii and border, including separate rings
  for translucent borders.

### Rounded ancestor clips

Layout supplies a rectangular intersection. For `overflow-hidden`, scroll
views and lists with rounded corners, the scene also links each descendant
draw to its nearest [rounded clip](abi.md#rounded-clips). Each clip keeps the
original ancestor box, clockwise radii and a link to the next ancestor. One
slot per clipping parent and one temporary index per node come from caller
memory. A cached run takes its new parent's index before compaction. A clipped
fill cannot hide an earlier draw across the corners or clear the screen.

The painters test a single pixel centre against every arc before blending.
This chooses a binary intersection rather than multiplying fractional masks
into overlapping children. `Frame::hit` walks candidates in reverse paint
order, skipping the clipping box and its descendants outside the arc. It
uses the same geometry for taps, hovering, focus and wheel input. The raw
layout hit test knows only the rectangular bounds.

Screen readers and the accessibility tree report only the part of a control
inside the viewport, even without a transform or a clipping ancestor.
Without transforms, a rounded ancestor makes both readers report whole
pixels by centre, even between the corner arcs during a fractional scroll.
The [host and guest test](../../crates/inuit-abi/tests/controls.rs) checks
partial and fully hidden rows at three scales. A fully clipped row
keeps its place in reading order with a zero rectangle. The element tree
still gives its full layout box. For inline links, clip each cell to the
label and its ancestors before combining the visible cells. Otherwise a
hidden line can widen the reported bounds of a shorter visible line.
The plain layout builds cells for links before focus so the first tap and
the reader both find the link without waiting for an underline.
Inauguration checks a link row for printable ASCII and counts its visible
bytes in one pass. Spaces and tabs count as blanks. Other controls and
non-ASCII bytes rule out this shortcut, as the [guest cases](../../crates/inuit-abi/tests/inauguration-layout-guest.rs)
check for all 256 byte values. On one unclamped line with nonnegative
tracking and one glyph per visible byte, the next span's first
glyph gives the tap boundary. When that span starts with a space or tab,
the previous glyph's advance and tracking give the boundary instead. A split
between blanks, a trailing blank or a ligature still needs ordinary placement.
The host and guest add a blank's advance and tracking together before
moving the pen. Adjacent links share the resulting edge: the exact edge
belongs to the next link, as the [tap tests](../../crates/inuit/tests/links.rs) check.
Mixed directions and truncation still need a copy to reposition the ink.
Row identity uses the same groups of inline spans, borrowing their labels
and actions without building paths or measuring bounds a second time.

### Bounded effects

The [table](abi.md#effect-table) follows the draws in the same allocation.
`split_effects` separates the two slices without copying. The scene assigns
effect indices after removing hidden draws, so a cached node never supplies an old
index. Repaint compares parameter bits, since a colour word need not be a
valid floating-point number. A changed table invalidates the frame. Otherwise
Metal can replay just the damaged rectangles against the original table.

Each number selects code built into every painter. A screen can supply eight
parameter words and name two pictures, never supply executable code, sample
the framebuffer or paint beyond the draw rectangle. Crepuscularity Native 0.7 supplies
`backgroundGradientDirection`, `backgroundGradientFrom` and `backgroundGradientTo`.
Layout fixes the box size before the scene turns the direction into a segment
in device pixels. For `radial`, the scene uses the centre and half the shorter
side. Native 0.7 preserves `bg-gradient-radial` in the class list. Incomplete
triples leave the ordinary background in place.

For fills, borders, gradients, shadows, masks and pictures, Metal, Vulkan
and software round coverage to a byte, then truncate the product of coverage
and source alpha divided by 255. Rounding only after the multiplication
changes a single layer by at most one alpha step, but repeated layers make
the error visible. A border takes the difference between rounded outer and
inner coverage. The fill uses the inner coverage, then the border paints over it.

`shadowRadius`, signed `shadowOffsetX` and `shadowOffsetY`, and `shadowColor`
produce a separate draw before the fill. The scene translates and expands its
bounds so damage tracking includes the penumbra. Only ancestors clip it.
The [falloff](abi.md#effect-table) uses the signed distance to the rounded box,
so a guest needs neither an intermediate texture nor a blur pass.

Native 0.7 supplies one `cornerRadius` and keeps `rounded-t-lg` and other
directional utilities in `style.classes`. The reader applies each style's
classes in order, starting with the base and then the state overrides. A
side or corner class leaves the other corners alone. On an otherwise unstyled
button it leaves them square. Rectangle records store the radii clockwise
from the top left, each capped at half the shorter side. A picture record
uses its detail words for source coordinates and keeps one uniform radius.

Each record also names the rectangle it is confined to. Nothing is drawn outside
it, so a box that cuts off its content is honoured by every backend in the same
way.

### Draws hidden by a solid fill

The scene neither reserves nor writes a separate record for a fully
transparent solid fill. A field with that fill still draws its outline,
text and caret. A gradient still needs its own effect record. Transparent
text keeps its layout but needs no glyph records or masks when all its
spans are transparent too. For mixed ink, reservation and painting use the
same glyph-to-span mapping so only visible glyphs take slots, including
in ligatures and reordered runs. Focused links with transparent ink need
no underline records. A visible span or placeholder keeps its own colour.
The host skips invisible glyphs before converting colour emoji to images.

A node that lies outside the screen writes no record: the list of 320 rows
of the companion screen keeps only the rows that reach the viewport, and the
glyphs of the others are not looked for in the atlas. Room is left for a focus
ring and for a glyph that overhangs its line.

Before handing the list to a painter, `inuit-scene` removes a draw when a
later opaque rectangle and its clip both contain the whole draw. Only square,
borderless fills on whole pixels qualify: a rounded or fractional edge can
let the earlier colour through. A fill starting below all earlier top edges
or to the right of all earlier left edges cannot hide a draw. The Rust pass
also skips fills ending before every earlier right or bottom edge, so rows
and columns can skip the search in reverse order too. A tied edge still
qualifies. An isolated group cancels compaction before any write, even if
the group follows a possible cover or carries a clip index. Otherwise both
implementations stop measuring at the last opaque rectangle but still move
trailing glyphs and images when compacting the caller's buffer in place.
Each search skips the marked prefix. Marks stay set until the run pass,
which still sees every draw. If the last searched fill and its clip contain
the next fill and its clip respectively, nothing before that fill can be
newly hidden. The search still tests the fill itself and all draws since.
For 8,192 coincident opaque fills with identical full or inset clips, the
containment loop visits 8,191 draws instead of 33,550,336. Alternating
unrelated covers with a visible first draw can still take quadratic time.
If that last rectangle and the draw immediately before it touch along an
edge, the shared strip can hide up to 64 preceding draws across the seam.
Side-by-side panels cover only their common rows, stacked panels only their
common columns. A gap or a single shared corner gives no coverage.
Both panels must pass the solid-fill test and each clip must contain its
entire panel. The two colours and records stay separate. This adds one
bounded scan without allocating space for spans or changing any clip.
The guest rebuilds empty or partial runs after compaction so moving a cover
reveals the text again. Live frames save runs before compaction. On a direct
text edit, an unchanged placement and clip
let both reservation and drawing skip viewport calls for an empty run.
Grouped paint has no per-node runs, so its empty output never proves this.

On the shared Mac at `e68b429`, the pass paid for itself only where a sheet
hid rows. The times below are microseconds, the median of five release runs
of 100 alternating software paints per side. Each pair drew identical bytes.
The pass alone excludes copying the input. These are not guest timings.

| Screen | Records before → after | Paint before → after | Pass alone |
| --- | ---: | ---: | ---: |
| Companion example, 780 × 1688 | 253 → 253 | 528 → 534 | 0.67 |
| 200 rows, 320 × 32 each, nine glyphs per row | 2000 → 2000 | 1673 → 1724 | 2.92 |
| Same list, opaque sheet over the last 100 rows | 2001 → 1001 | 1764 → 851 | 10.96 |

The first two lists did not change. Their paint differences are timing noise.

The same list feeds four backends.

| Backend | Where it runs | State |
| --- | --- | --- |
| The processor, `inuit-soft` | Everywhere, and alone in Space's guest | Built and tested |
| Metal | macOS, iOS and Mac Catalyst | Built, shown in a window on macOS and in a view of a host app on Mac Catalyst |
| Vulkan | Linux, Windows, Android and macOS through MoltenVK | Linux copies offscreen pixels to the window. Win32 and Android can present through a swapchain. Physical device trials remain open. |
| [GLES 3.1](linux-display.md#desktop-gles) | x86-64 GNU/Linux, opt-in | Inauguration owns the EGL context and dispatches the compute shader with Vulkan's packed records. Mesa passed the software comparison. A physical GLES-only board remains untested. |

[`vulkan::Renderer`](../../crates/inuit-gpu/src/vulkan.rs) calls Vulkan through
`ash`. One compute invocation owns one pixel and walks the 64-byte records in
order. That keeps clipping, border composition and integer blending in the
[shader](../../crates/inuit-gpu/src/paint.comp) without a render pass or
per-record synchronization. The cost grows with pixels times records. The
input, pages and BGRX output must fit one host-visible, coherent storage
buffer. Vulkan validates every page but copies pixels only for masks and
pictures the draws reference. Its directory lists masks, then pictures,
each through the highest valid reference of that kind. Gaps stay zero so
page numbers remain stable. The host caches and Metal textures keep their
usual lifetimes. A shader-to-host barrier and a queue wait precede readback. This is
a synchronous path for pictures, not a window swapchain.

The [build script](../../crates/inuit-gpu/build.rs) uses Naga only as a Rust
compiler for GLSL. It validates the shader IR and writes SPIR-V into Cargo's
output directory. It encodes the frame storage buffer with `Uniform` and
`BufferBlock`, the core SPIR-V 1.0 form, so Vulkan 1.0 needs no storage-class
extension. This keeps the source reviewable without a separate SDK,
a checked-in binary or a graphics framework at run time. The default Metal
build needs neither Naga nor Vulkan.

For Apple targets the same script asks `xcrun` for `metal` and `metallib`
for the target SDK. When both succeed, the renderer opens the embedded
library directly from memory. Otherwise it passes the same
[Metal source](../../crates/inuit-gpu/src/paint.metal) to the device compiler
at startup. The app needs neither an installed shader file nor Xcode.

The processor's painter is the twin of the graphics-processor shader. The
distance from a point to a rounded rectangle and the coverage of a pixel are
one function each, written to agree with the same two functions in the shader. A
test compares the two pictures on the keycap and on the companion screen, and
allows a difference of four levels in a channel. [The rules of the
painter](painter.md) say how it fills a row at once and decides most pixels
beside an edge without a square root, and a test compares the result with the
plain formula at every pixel.

The owner asked for the lowest layer that exists on each system, with as few
abstractions as possible. Inuit follows that rule in this order.

- On macOS and iOS it calls Metal directly and presents through a Metal layer.
- The window on macOS is made with AppKit directly. No window library sits
  between Inuit and the system.
- On [Linux](linux-display.md), Wayland and X11 receive pixels from Vulkan,
  opt-in GLES or the software painter. Direct DRM/KMS scanout remains separate work.
- On [Windows](windows-display.md), Win32 tries a Vulkan swapchain first,
  then offscreen Vulkan or software through a bitmap.
- On Android it calls Vulkan directly. The same compute shader draws the
  records into a storage buffer, and a copy presents the pixels through a
  swapchain on the surface of a window.
- A portable graphics library such as wgpu stays an optional fallback for
  machines where the direct route fails. It is not built.

The software path is also the graphics processor of Space's guest. Space has no
driver for Metal or for Vulkan in its guest, and it asked for no channel to the
graphics processor of the host. A device that the guest can see, such as its
virtio-gpu, receives the pixels Inuit paints. For a device that will draw more,
Inuit's records stay the scene format: they carry no pointer, so a driver in the
guest can read them.

`inuit_export_scene` describes the scene of a screen the way a device reads it.
It tells how many records there are and where the first one is, and it
describes each page of glyph masks and of pictures by its format, its size,
its stride and its place in the working memory. Every offset counts from the
start of that memory, so no pointer crosses into the guest. The scene lasts
until the working memory is used again. `inuit_paint` draws any list of
records with the processor from descriptions of the same shape, without
reading a screen, so a guest paints what its device cannot draw. The scene
reader resolves each page and its stride before drawing. Cached, exported
and direct scenes share one picture painter and one glyph painter.
For an untransformed glyph the software painter intersects the atlas columns once
and reads only the available part of each row, excluding stride padding.
When the rectangular clip contains both extreme pixel centres and there is
no rounded parent, it skips per-pixel clip tests. Otherwise it tests only
nontransparent samples. The screen
under `examples/scene/` is the first fixture for both: a clipped rounded box,
a line of text and a picture, with the pixels to expect and the working memory
it needs.

## From an `.inui` file to the screen

1. **Lowering.** On a host, `inuit-crepus` reads the `.inui` file with
   Crepuscularity's parser. Crepuscularity says what each class in the file
   means. Inuit adds no class of its own. It maps the tags of the format onto
   kinds of node and keeps parts of a screen that Crepuscularity's View IR
   leaves out, such as what a button contains.
   A template is made of parts: an `include` names a component in another
   file, found beside the file that includes it, and a tag that is not one of
   the tags of the format names a component in a file of the same name beside
   the template. Three built-in tags follow the component rule too: `progress`,
   `picker` and `tabs` name a component only when its same-named `.crepus`
   file sits beside the file being lowered. Inside that component file, the
   same tag names the built-in control so the component can wrap it.
   The attributes of the include or of the tag are the props of
   the component: a literal becomes the text it fills, and a path is read
   where the include stands, which is inside its loop when it is in one.
   With `item={row}`, both `href="/read/{item.id}/{item.slug}"` and
   `@click="retry:{item.id}"` read the current row, including inside an `if`.
   An expression of the component that names none of its props keeps reading
   the context of the screen, as it does without the component. A component
   can forward literals and paths through either an include or a component
   tag. In both grammars `:item={row}` on a component tag forwards the same
   row as `item={row}`, including into `:href` action holes. `role` and
   `aria-label` describe the expanded roots rather than naming props.
   A literal prop can fill a label, placeholder, section header, image source,
   alternative text, role or whole link. It can supply progress numbers,
   option and tab values and tab icons. A field's `bind`, a `disabled`
   condition and holes inside actions still require paths from the caller.
   A default `slot` keeps the caller's bindings even when the component
   declares a loop with the same name. Inuit rejects children without a slot,
   literals where a native attribute needs a path, and include cycles.
   A prop used only in ignored metadata, such as `value` on a `span` outside a picker, is
   [unknown in both forms](../../crates/inuit-crepus/tests/components.rs).
   Lowering one file is
   `lower_for_inuit_at`; `lower_for_inuit` lowers a bare source and refuses an
   include, because there is no file to look beside.
2. **View IR.** The result has the shape of View IR version 7, the JSON that
   `crepus native ir` writes. Space puts the same kind of JSON into its guest,
   so both consumers meet here.
3. **Reading.** `inuit-core` reads the View IR with the JSON object that binds
   it. It resolves every `if`, every `forEach` and every bound text, and refuses
   an expression that is not a plain path. A path is names joined by dots,
   and an item of a list may be named by its position, as in `items[1]` and
   `items.1`. A step holds one position at most, and brackets that hold
   anything but a whole number make a binding malformed: `query[bad]` is
   refused in a text and in an input, and is never read as the bare name
   `query`. Whoever keeps the state of a field writes nothing through such a
   binding. It draws stacks, text, buttons, spacers, dividers, scrolling
   boxes, lists, an input with its value or its placeholder, pictures and
   progress bars. A `progress` node keeps numbers or braced paths and sums in
   View IR. The reader turns it into an optional label and a row with a grey
   track behind the blue fill. A fractional edge blends with the track.
   The reader tree reports the same clamped value and maximum as the drawing.
   Metal, software and the guest use the same boxes. A `picker` reads its
   bound string, option values and labels at frame time. Its buttons split
   the available width equally, regardless of label length.
   Without an explicit value, `valueFromLabel` tells the reader to derive
   the key after resolving the label. A live direct-text caption does not
   hide the rest of the option: a nested control is refused before the caption
   path drops the option's children. A caption that is only text still lowers.
   The picker-only draft called this
   internal field `deriveValue`. Regenerate that draft's IR from the template
   before replaying it with the tabs reader. The program
   owns the selection. A `tabs` node uses the same buttons above the active
   panel. Each button keeps the resolved icon name in its semantics and
   the active one reports `Selected`. Resolved picker and tab keys must be
   unique. Both controls omit empty keys and use the original index for
   nonblank captions that yield no ASCII key. Omitting a tab never moves
   another tab to its panel. A picker exposes radio buttons with the selection as checked state.
   View IR keeps every panel, but only the selected one contributes
   layout, drawing records and hit targets. The reader refuses any other
   kind of node by name.
   A binding that the data does not hold draws nothing for the node that
   reads it: an empty text, no rows from a loop, no picture. A bar is shown
   with data that changes shape, before its first search and after it. A
   screen is refused only when its data is not one JSON object, or when a
   binding is not a plain path.

   In `for row in {rows}`, a box with `h-[{row.height}px]` takes its height
   from that row. `w-[{row.width}px]` does the same for its width. Lowering
   keeps the paths in `style.heightBind` and `style.widthBind`. The reader
   scales each number like a literal length and leaves the dimension unset
   when the row has no number for it. A literal such as `h-[17px]` still
   goes through Crepuscularity unchanged.

   A size, a weight, a family or a colour named on a box reaches the text
   inside it, as `font-semibold` or `text-red-500` on a box does in a
   stylesheet, unless the text names its own.
   A border named for one side, as `border-b` names one under a box, belongs
   to that side alone: it takes room there and is drawn there. A border named
   for every side after it, as `border` does, sets every side.
   An empty input shows its placeholder also when the lowering keeps a
   placeholder bound to the data as the label of the field. The indented
   parser can store `:placeholder` with utility classes. Both template forms
   [check it alongside ordinary attributes](../../crates/inuit-crepus/tests/web_elements.rs)
   so a second placeholder cannot silently override the first. A colour the
   template names for the placeholder, as `placeholder:text-[#a6adc8]` does,
   is kept as `placeholderColor` and drawn with it. A placeholder that names
   no colour is drawn in the colour of the text at half its strength.
   An input that has the focus also shows its caret, its selection and the
   text an input method is composing. Whoever draws the screen keeps that state,
   and says where the caret is through the context, which the reader already
   resolves: under `inuit.fields`, by the key of the input, as in
   `{"query":"files","inuit":{"fields":{"search":{"caret":5,"anchor":0}}}}`.
   `caret` and `anchor` are byte offsets in the text of the field, and `marked`,
   when present, is the range of the text being composed. The format gains no
   field for this, and a context that says nothing draws no caret.
4. **Layout.** `inuit-layout` gives every node a rectangle. A stack lays its
   children along one axis with a gap. A child keeps a size it names, grows to
   share the room left over, or takes the size of its content. A child that
   grows is measured after the other children and fills the room they leave:
   a `flex-1` button before a `Deny` button leaves `Deny` the width of its
   label. When a growing child reaches its maximum width in a row or height
   in a column, the other growing children share the remaining room by their
   grow factors. Layout sums the factors in double precision and rounds each
   share to a single-precision size. Margins and gaps keep their sizes. If every child reaches
   its maximum, justification positions the group in the remaining room.
   A size the
   caller only limits is not filled: a stack that is limited is as large as its
   content unless it asks for all the room, as `w-full` does, and a stretched
   child fills the stack only where the stack's own size is fixed. A button
   lays its content out in a row, with the gap its classes name, so a button
   is as wide as its label and its padding until the template asks for more.
   The border of a box lies inside its rectangle and takes room from it: what
   a box holds starts inside its border, and a box as large as its content is
   larger by its border. Text applies its width and height limits before
   subtracting padding. Wrapping, alignment and caret placement use that inner box,
   including in grids and overlays. Text breaks inside a word only when
   the word is longer than a whole line. A row that is told to wrap continues
   on a second line when it has no room. Each child of such a row is measured
   against a whole line less its horizontal margins, so one that does not fit
   moves whole to the next line, with its own width, height and text. The row
   [line planner](../../inaug/layout/stack.in) adds the gap before the next
   width. It breaks a nonempty line only when the result exceeds the room
   by more than 0.01 points. Measurement keeps the totals. Placement saves
   the breaks in scratch and justifies the last line from the running totals.
   Under a limit the row takes the widest
   line and the sum of the line heights, including gaps and margins, unless
   it asks to fill the room. It justifies each line in that final width. A wrapped
   row measures automatic heights before stretching them to the height of
   their line. Children with explicit heights keep them. Even without explicit
   wrapping, a row moves a text node to the next line when its longest word
   cannot fit in the remaining space.
   The caret of an input is placed after the character it follows, where the
   glyph of the next character starts, so the kerning of a pair moves the caret
   with the text. The selection and the composed text run between the
   characters they cover. An input whose text is wider than the field is
   shifted so that the caret stays inside it.
5. **Text.** `inuit-text` works in two stages. Shaping turns each character into
   a glyph and an advance, and moves it by the pair kerning the font holds for
   it and the glyph before it, read from `GPOS` or from the `kern` table. Line
   breaking decides where each line ends. In each lookup of `GPOS`, only the
   first pair subtable that holds a pair counts, so a pair is kerned once.
   A shared face caches each pair and its signed adjustment in one atomic
   word so a concurrent eviction cannot change the spacing of another pair.
   Targets without 64-bit atomics read the font directly.
   An `IgnoreMarks` lookup can pair a Latin base with the letter after its
   accents. If a wrap or ellipsis removes that letter, the guest restores
   the base's unpaired advance before positioning the marks.
   After wrapping, the plain guest tries the font's `mkmk` anchors from the
   preceding zero-advance mark's placed origin, then `mark` anchors from the
   original base. Without either pair the mark stays at the pen unless the
   font lacks a GPOS header and supports fallback placement. Only the ink
   moves. A space, a missing glyph or a change of line or face ends the stack.
   Control characters keep their source positions without drawing a glyph.
   Tabs still advance and newlines still break the line. A character absent
   from the font still draws its missing-glyph box, as the [inline comparison](../../crates/inuit-abi/tests/rtl_marks.rs)
   checks with U+0378 beside controls from both Unicode control ranges.
   For Hebrew fields, [Inauguration](../../inaug/layout/layout.in) supplies
   the modified combining classes before attachment. The field orders equal
   classes stably. [Host and guest checks](../../crates/inuit-abi/tests/inauguration-layout-guest.rs)
   cover U+0590 through U+05C7 and two code points outside that range.
   The plain shaper prefers the primary font's precomposed glyph for 169
   ASCII letter and mark pairs: Latin-1, Latin Extended-A and the remaining
   cedilla and ogonek pairs. When the Latin `ccmp` rules split that glyph
   back into its base and mark, the guest draws both in one source cell.
   A later rule can rejoin them. A split and a ligature in the same label
   can cancel in the glyph count, so colour replay checks the substitutions
   before assigning ink to spans. When U+0300–0314 precedes a cedilla or ogonek,
   it composes the lower mark first if the font has that pair. The upper mark
   takes the second two-byte slot, even across an inline style boundary.
   It leaves the source untouched. Both the line and
   [its cells](../../crates/inuit-text/src/tests.rs) consume the same bytes.
   Inline paint uses those positions so the next glyph keeps its own colour
   even if the boundary between two bindings moves on a cached frame.
   For fonts with glyph classes, a missing combining accent in a Latin
   single-line field keeps the missing glyph's width but shares a caret
   cell with its base. In a label it wraps with its base and interrupts
   kerning. Mixed Hebrew links with
   Latin accents add advances in visual order so a rounded edge belongs
   to the same link as on the host.
   `inuit-text/build.rs` extracts those ranges from `unicode-bidi` at build
   time so the guest needs neither the allocator nor a second Unicode library.
   The same pass records changes of direction class for alignment and arrow
   keys. Both use the first strong character outside directional isolates,
   stopping at the first paragraph break. This sets the paragraph edge.
   Fields and inline labels can also reorder runs as described below.
   `leading-4` sets a 16-point line,
   `leading-[19px]` sets 19 points and `leading-tight` uses 1.25 times the
   inherited or explicit font size. Without units or a class, `lineHeight`
   through 2 is a font multiple and larger values are points. Without a
   height the font supplies its own. `truncate` limits text to one line and
   `line-clamp-N` to N. Only a cut line ends in an ellipsis, or three dots
   if the main font lacks that glyph. A mask is then made from the glyph's
   outline. For TrueType, CFF and CFF2, four scans inside every pixel row
   give exact coverage along each scan. If a CFF2 glyph ends without a close
   callback, Inuit joins the final point to its contour start before scanning.
   Overlapping contours use a
   [nonzero winding count](../../crates/inuit-text/tests/fonts.rs) wide
   enough for every segment, with one byte per crossing direction. A scan
   keeps up to 64 coverage values and 16 crossings in 336 local bytes.
   For longer outlines the [rasterizer](../../crates/inuit-text/src/raster.rs)
   selects segments that can reach any of the four samples once per row.
   It keeps up to 16 segments in 256 more local bytes. If more qualify,
   each sample scans the original slice starting at the first candidate.
   Each crossing enters the scan in x order with its winding direction.
   Unsigned truncation clips the starting column to zero. An exact right
   edge contributes nothing to the next column. The [mask tests](../../crates/inuit-text/tests/fonts.rs)
   cover fractional gaps and outlines that cross both sides of the mask.
   A nonempty mask saturates its top
   bearing when negating the lowest signed 32-bit coordinate.
   Wider rows borrow coverage from scratch. A seventeenth crossing moves
   the scan to scratch once for the rest of the glyph.
   [ScratchMasks](../../crates/inuit-text/src/lib.rs) keeps each mask's pixels
   for the frame but reuses one list of outline segments across glyphs. A
   [cached frame](../../crates/inuit-abi/src/cache.rs) copies each new mask
   into the caller's persistent cache before returning both the pixels and
   the outline to scratch. The [cold-cache test](../../crates/inuit-abi/tests/cache.rs)
   draws 38 different masks with 32 KiB of temporary storage and compares
   every pixel with an uncached frame. Both full and viewport
   scenes round the pen before applying the mask bearings. They saturate at
   the signed 32-bit limits so [distant glyphs](../../crates/inuit-scene/tests/viewport.rs)
   stay on the same side of the screen. A variable font is
   set to the weight a text asks for. A host gives a sans font and can add a static bold
   file for it, a serif face and a monospace face. The shaping cache keys on
   the family as well as the size and weight. Registering a serif face clears
   old shapes and masks but keeps the fallback order. For a static serif,
   shaping and the atlas use its optional bold companion at weights of 600
   and above. Otherwise the registered serif supplies every weight. Without
   a regular serif, both use the sans family.
   The host can append fallback faces with `Host::add_fallback`
   or repeated `--fallback <file>` options to `render` and `window`. The list
   starts empty. On macOS `system_fallbacks()` tries Apple Symbols for keyboard
   signs, Arial Unicode for wider coverage, Zapf Dingbats for ornaments and
   Helvetica for ordinary text. The host reads Apple Color Emoji only when
   it measures a symbol in the font's ranges that none of the supplied faces
   covers. It tries once and keeps the font until the host drops. On a cache
   miss the host atlas tries COLR layers in palette zero, then the glyph's
   SVG, then a bitmap (`sbix` PNG or JPEG, CBDT PNG or BGRA), before falling
   back to an outline. If the SVG names glyphs, even in its definitions,
   an absent ID cannot borrow the rest of the drawing.
   Static COLR v1 can intersect two active clip boxes, including translations,
   axis-aligned scales and reflections on a referenced glyph. For nested or
   transformed boxes the atlas keeps the old fallback at every scratch size
   if the face is variable, has sbix or CBDT, or the base glyph has an SVG
   record or outline. A third box, off-axis or singular box transform, or
   nested outline clip takes the fallback path for the whole glyph.
   For both SVG pictures and glyphs, the [rasterizer](../../crates/inuit-image/src/svg/mod.rs)
   applies group opacity after drawing all children. The first child of a
   clear surface can reuse it and scale alpha in place. Later translucent
   siblings need a separate layer to preserve the ink beneath them.
   A CBDT bitmap must fit its CBLC record. Equal offsets mean no bitmap.
   The atlas keeps the shaped advance and positions the picture
   relative to the baseline. When the host assembles a frame it gives
   each distinct colour glyph and text opacity a picture page after the
   screen's own pictures. Opaque text borrows the atlas page. For partial
   opacity, Inauguration scales the alpha bytes in a frame-local copy.
   Repeated glyphs at the same opacity share that copy even if their text
   colours differ. Both painters draw the image without tinting it.
   When a space or tab between words overflows the line, it ends that line
   without indenting the next word, even when the two words use different faces.
   `inuit-text` borrows the faces. A placed glyph carries its fallback number
   (zero for the main face) into the atlas key, since two faces can assign the
   same number to different glyphs. The single-font guest keeps zero and its
   cache format stays the same.
6. **Pictures.** A picture comes from a file beside the screen, from a data
   address that holds it as base64 text, or from pixels the context holds.
   Bound RGBA pictures require positive whole dimensions that fit `u32` and
   exactly four samples per pixel. The reader checks the product for overflow
   before reserving the sample bytes once in caller scratch. A PNG
   or a JPEG file is read by `inuit-image` without an operating system. The
   picture is placed in its box in one of three ways: stretched to fill the box,
   enlarged to cover the box with its middle kept, or shrunk to fit inside the
   box and centred. Its corners are rounded when the node names a radius.
   A `path:` source describes drawing commands. When either dimension is
   missing, [layout](../../crates/inuit-layout/src/lib.rs) asks the caller's
   `TextMeasurer::image_size` for a natural size. Explicit dimensions win,
   and the usual minimum and maximum constraints still apply. The default
   measurers leave unspecified dimensions at zero and never open a path as a file.
7. **The scene.** `inuit-scene` writes the drawing records, a box before
   everything inside it. A box is filled first and its border is drawn over
   the fill, so a border that is translucent, as `border-[#ffffff1f]` is, shows
   the box under it and not what lies behind the box. A border named for one
   side is drawn on that side alone. For an input that has
   the focus it writes a
   translucent highlight under the selected characters before their glyphs, and
   after them an underline under the text being composed and the caret as a bar
   one device pixel wide.
8. **Drawing.** A backend draws the records: the processor with `inuit-soft`,
   or a graphics processor with its own backend.

A script replays input on the laid-out screen. A tap is taken at the centre of
the node a key names. A step that names a node or a point is a tap unless it
says `type`, `press` or `paste`. A step that says `"type":"tap"` is a tap when
its key names a node that is not an input. With the key of an input it types
the word `tap` into the field. A tap on an input by its key is
`{"key":"search"}`. The topmost node under the point is found, and the
nearest node above it that reports an event gives its event string. A step may
also type into a field: `{"key":"search","type":"files"}` puts text in the field
a key names, `"press"` presses a key such as `backspace`, `left`, `shift+left`
or `cmd+a`, and `"paste"` puts text in as the clipboard would. Without a field
name, `cmd+a` reports its shortcut and selects all the text in the input with
keyboard focus. With no input focused it only reports the shortcut. In a named
field, `alt+left` and `alt+right` skip separators and cross one word in
logical order. Letters, numbers and underscores form words. Movement keeps
graphemes whole, and Shift keeps the selection anchor fixed. The step gives
the field the focus first, as a click on it does. After a step changes the
screen, the screen is read again with the state of the fields, the focus and
the pointer in the context, so the next step meets the screen as it was drawn,
and the edit of one field is kept when the next step moves to another. Each
change of a field's text
prints one line,
`{"change":"files","id":"…","key":"search","path":"screen/#0/search","type":"change"}`,
with sorted keys and a new `id` for each change.

## The milestones

1. **Draw one screen headlessly.** Render the [companion example](../../examples/companion/)
   to a PNG, print its element tree and replay a scripted tap to produce a
   JSON event. *Done with the processor alone.*
2. **Draw the same screen in a window on macOS, with Metal.** The window layer
   shows the screen, and a test compares the picture of Metal with the picture
   of the processor. *Done.* The companion screen shows in a window, a click
   in the window reaches the screen as a tap, and the two pictures agree on
   the keycap and on the companion screen. A click on an input gives it the
   focus, and typing into it shows in the window: the view is a text input
   client of AppKit, so an input method that composes text from several strokes
   shows what it is composing underlined until it is confirmed.
3. **Draw on Linux and Windows with Vulkan**, and on a screen without a
   compositor through DRM and KMS. The offscreen backend and the tested
   [flip sequence](../../crates/inuit-gpu/src/kms.rs) exist. Native driver
   tests, DRM/KMS host calls and actual scanout remain.
4. **Reach phones.** The same screen on iOS and Android, with the platform's
   own font service beside Inuit's own. A program on a phone reaches Inuit in
   its own language, directly with Objective-C, Objective-C++ or Kotlin, or
   through the library of Inauguration for any language, so the view layer of
   each phone has a plain C interface.
   `inuit-ios` draws in a UIKit view on iOS and Mac Catalyst. `inuit-android`
   draws on an Android surface. See [phone interfaces and checks](phones.md)
   for the host examples and the limits of device testing. On the Android
   emulator a test keyboard displayed `ni` while composing and then confirmed
   `你好` in the field. Composition on iOS still needs verification.
5. **Serve Space.** A narrow C interface over the core, a payload and its
   manifest are written and built, and Space's packager applies the payload's
   base-relative fixups. Space ran the payload of 2026-12-21 in an x86_64
   guest with no operating system and drew all 16 of its templates in two
   states each. In Space's compositor, the [Files client](https://github.com/softwarecorporation/space/blob/1e98984e526abf35999ddafacfb6124436fce77c/components/desktop/window-files-inuit.in)
   draws the Enter key into a private 44×20 tile. The [QEMU check](https://github.com/softwarecorporation/space/blob/1e98984e526abf35999ddafacfb6124436fce77c/scripts/check-inuit-files.py#L53-L100)
   matched all 3,520 pixels across idle and hover in Orbit and Alpenglowed.
   It reconstructs corner coverage against each shell's background. This
   checks one control, not all 16 templates or a physical device consuming
   exported scene pages.
6. **Draw everything a template can describe.** A list scrolls with the wheel
   and a row is brought into view by its key, pictures are drawn, and a field
   takes typing on macOS and headlessly. Full OpenType shaping remains to be
   drawn. The painter applies pair kerning. PNG accepts ordinary and Adam7
   rows at all standard depths. `inaug/image/png.in` expands packed grayscale and
   indexed samples directly into the output after bytewise unfiltering.
7. **Keep a steady frame.** Live screens reuse unchanged subtrees and records.
   With `inaug/data/binding.in` linked, a live screen can replace one nonempty,
   unescaped JSON string at a time. It checks every byte outside the binding,
   updates all uses and shifts later offsets. The changed paths rebuild their
   layout and accessibility labels. A different viewport, interaction state,
   derived text, string-dependent action or ambiguous edit takes the full reader.
   The guest reuses an unchanged frame, keeps the layout and the records of
   unchanged subtrees when its data changes, and repaints only the damaged
   region. Metal windows replay records in damaged rectangles.
   [Springs](animation.md) keep time across missed frames, but no node uses one yet.

## Decisions and open questions

- **Inuit is written in Inauguration.** The owner asked for Inuit to be
  written completely in Inauguration, as the point of `.inui`, and for a crate
  or library in another language to be used only as Inauguration handles it.
  The crates above are written in Rust, because Inuit began there. A part
  moves when it has been written again in Inauguration, bound there to the
  Rust it replaces, and the tests and the pictures show no difference. Until
  then the Rust stays, and the two consumers keep what they have.
- **Inuit's own code is under the ISC licence**, whose text is in `LICENSE`.
  Every dependency is recorded in `THIRD_PARTY.md`, and each is under MIT,
  Apache-2.0, ISC or BSD.
- **The keycap fixture is pinned to the bytes Space wrote.** Space's CI pins
  `crepus` 0.16.5, whose View IR of `ui/shared/keycap.crepus` is kept as
  `examples/keycap/keycap.v7.json` with the hash Space quoted. The `crepus`
  0.11.0 on the runner writes version 5, and `crepuscularity-native` 0.7.0
  writes version 7 with the class names kept. Inuit's reader accepts all three
  shapes.
- **Crepuscularity's View IR leaves out parts of a screen.** A button with
  elements inside it becomes a label alone, and the inset of a list is not
  written. Inuit's own lowering keeps them. Crepuscularity could write them
  too, and then one lowering would be enough.
- **The keyboard of a phone follows the focus of a field.** A view of Inuit on
  a phone takes the keyboard when a tap gives a field the focus, and gives it up
  when the field loses it. It does not take the keyboard when the screen
  attaches, as the window on macOS does, because a phone would then raise its
  keyboard for a screen with nothing to type in. The view knows that a field has
  the focus because the screen reports the field after each frame, through
  `Frames::field`.
- **The view of a phone claims Tab.** UIKit keeps Tab for moving between its
  controls and never hands it to a view that only reads presses, so the view on
  iOS claims Tab as a key command of the first responder. The screen then
  reports it like any other key that gives no text.
- **The state of a field belongs to whoever draws the screen.** A window keeps
  the text, the caret and the selection of the field that has the focus, and so
  does a guest; the core only edits them with pure functions. The state reaches
  the reader through the context, under `inuit.fields` by the key of the input,
  because the format has no field for a caret and `inuit_render` takes nothing
  beyond the View IR and its context. An input inside a loop is bound to the
  item of its turn, as `item.label` is. The reader resolves that to where the
  value lies in the context, `rows[1].label`, and keeps the result as the
  binding of the node, while its key stays `rows[1]`. A list that is itself an
  item of a list names its items after a dot, as `rows[0].1` does, because a
  step of an address holds one position. Whoever keeps the state of the field
  writes its text back through that binding, so the edit reaches the row the
  input belongs to. Positions are byte offsets in UTF-8, and
  a character is one Unicode scalar value: a grapheme cluster made of several
  of them is deleted one at a time.
- **A window without menus reads Command-A and Command-V itself.** AppKit finds
  those two in the Edit menu, which a window of Inuit has not, so the view takes
  them as select-all and paste after reporting their shortcut lines.
- **Simple text layout** joins `ff`, `fi`, `fl`, `ffi`, `ffl` and `tt` in the order
  the font's default Latin or fallback script lists them in `liga`. Geist
  renders `ffi` as `ff` followed by `i`. Instrument Sans joins all three
  letters despite having no `ff` pair. A span boundary or non-joiner prevents
  a substitution across it. Inline labels can mix unmarked Hebrew letters,
  Latin letters, digits, spaces, tabs and `, . + - $ % # ₪ € £ −` with or
  without ligatures. Measurement and link replay share the same character
  check. Each character in that set starts a grapheme, so measurement skips
  repeated boundary checks. A combining mark restores full checks for the label.
  A number after Hebrew reads left to right inside the right-to-left group. A number after
  Latin stays with the Latin run. The guest resolves these groups across link
  boundaries and places them separately on each line. In `אב 12 34`, the space
  between numbers follows the paragraph direction, so `34` appears to the
  left of `12`. The [inline tests](../../crates/inuit-abi/tests/rtl_marks.rs)
  split links even within a number and compare fresh and cached guest pixels
  with the host. For unclamped text the guest counts changes of link or
  direction and allows a split per line break before reserving cells. The
  alternating link test fits 2,049 visual intervals in a 256 KiB arena,
  with or without a one-line clamp. A single visible row without tabs or
  a marker uses the same count when clamped. A row showing only the marker
  needs one cell. Other clamped labels grow as they encounter visible runs.
  For Hebrew-first labels in this set, the guest shapes each span once before
  wrapping, as the host does. At 51.5 px the Instrument Sans `fi` in `אב five`
  forces a second line. A span boundary between the letters keeps the text on
  one line. The [scratch test](../../crates/inuit-text/src/tests.rs) covers
  both cases and a buffer one byte short.
  The guest moves the ink and focus underlines together. Cached glyphs keep
  their source order and span colours. The [scene](../../crates/inuit-scene/src/lib.rs)
  paints each line in visual order so overlapping masks blend in the same
  order as on the host. Each wrapped line uses the paragraph direction. The ellipsis
  takes the parent colour and no underline, even when it is all that fits.
  When replaying [plain linked text](../../crates/inuit-text/src/lib.rs), the guest
  gives the ellipsis its own cell outside the links. A linked space or tab
  that wraps onto a blank row before the ellipsis still accepts taps on that
  row, as the [tap test](../../crates/inuit-abi/tests/action_at.rs) checks.
  When even the ellipsis cannot fit, the hidden row has no tap target.
  A measurer that reports glyphs without cells still gets insertion stops
  for visible spaces. Layout distinguishes the two cases by measuring a
  space and a letter together with the first span's style.
  The last link keeps its tracking gap but loses any kerning with the first
  hidden letter. A link still covers earlier letters when
  negative spacing pulls punctuation back over them. Overlapping Hebrew links
  take taps in visual order, keeping embedded digits in reading order. Tabs
  separate kerning pairs and follow the surrounding text direction. A control
  before the ellipsis adds no missing-glyph width. On earlier lines the focus
  underline and tap area stop at the unkerned edge of the last letter, even
  when its former neighbour starts the next line. If negative tracking pulls
  the ellipsis over an earlier link, both renderers clip left-to-right links
  at the marker. In right-to-left text the marker wins the tap, but the
  underline still covers overlapping ink.
  When a long word breaks inside a kerned pair, the line breaker checks the
  final letter again without its neighbour. Inauguration adds the tracking gap
  only before a marker and tests the resulting width against the same rounded
  limit on the host and in the guest. If it no longer fits, that letter
  moves to the next row or gives up its place to the ellipsis. Earlier rows
  keep their full width when the last row contains only the marker.
  After a break at a space or punctuation, layout measures the moved word
  from the new row's origin so it can break again if necessary.
  Clamped text still measures the widest unbroken piece of the whole input.
  It stops wrapping at the last visible row and reserves placed glyphs only
  for visible clusters and the marker. Styled text reuses the paragraph's
  direction levels. Cached runs recover those levels only when a visible
  line needs shaping again.
  Single-line fields can mix unmarked Hebrew, ASCII letters and digits,
  Latin ligature characters (U+FB00 through U+FB06) and `, . + - − $ % # ₪ € £`.
  In both labels and fields, [Inauguration](../../inaug/layout/layout.in)
  keeps a single comma, period, plus, hyphen or minus between digits inside the number.
  A run of `$`, `%`, `#`, `₪`, `€` or `£` joins the number if it touches a digit. A space
  breaks that connection. The [direction walker](../../crates/inuit-layout/src/rtl.rs)
  asks once per run, even when a link splits the symbols. See
  [UAX #9, W4 and W5](https://www.unicode.org/reports/tr9/#W4).
  A pasted `ﬃ` occupies one cell. Typing `ffi` gives three cells even when the font
  draws one glyph. The guest reorders cells even when scripts touch. In `Aאב12`,
  the number moves with the Hebrew group but still reads `12`. The outer
  caret follows the paragraph and the inner stops follow the number. A click
  exactly between two stops picks the earlier source byte, as on the host.
  The [field tests](../../crates/inuit-abi/tests/field.rs) compare selection
  pixels and the [stop tests](../../crates/inuit-abi/tests/rtl_marks.rs)
  check clicks against the shaped text. In a supported single-face run,
  missing spacing characters such as `א` and `₪` keep separate visual cells
  with the font's missing-glyph advance. Combining marks stay with their base.
  Spaces at either end or between unlike scripts follow the
  paragraph direction. Trailing spaces stay selectable outside the ink width.
  Each cell keeps its source byte range for clicks and selections, including
  equal halves or thirds of a Latin ligature. Pair kerning prefers the Latin script before the default
  script and stops at span boundaries. A leading number can inherit Hebrew
  from the next letter in its span even though the digits run left to right.
  When wrapping reshapes a line with a right-to-left edge, that search stays
  inside the line. It counts both letters of a joined `tt` in the source.
  Focus underlines group adjacent cells in visual order after that choice.
  Guest snapshots keep the byte end,
  letter spacing and size of each span in 12 bytes. Moving a boundary through
  `AV` or changing its size reshapes the pair. Changing focus alone reuses
  its positions. When a span overrides the parent size, the guest reserves
  four scratch bytes per source scalar for sizes after composition. The
  largest em on each row sets its natural height and shared baseline. A
  requested line height is a minimum for inline labels, even when all spans
  have the same size. The
  [inline size test](../../crates/inuit-abi/tests/rtl_marks.rs#L40) compares
  fresh and cached frames with the shaped host, including focus changes,
  wrapping, tabs, Hebrew and combining marks. Letter spacing ends before the
  final caret. This path handles selected Latin accents and Hebrew marks,
  not general script shaping. For a missing
  printable character, including a space, the first fallback that maps it
  supplies the glyph and advance before line breaking. Otherwise the main font
  supplies them, including glyph zero when no face has the character. The
  baseline and line height stay with the main font. Only neighbours in the
  same face kern. For a variable font the guest applies each span's weight,
  width, slant, optical size and italic coordinates to advances, pair kerning
  and outlines. Explicit pairs and class pairs read their GPOS deltas from
  the GDEF variation store. Without a readable ten-byte GPOS header, the
  font reader supplies the advance and ink bounds to Inauguration's
  `inuit-layout-free-mark`. It centres ordinary above and below accents on
  the advance and stacks successive accents on the same side in signed
  font units before the guest converts them to pixels. A missing
  lookup inside a readable table does not trigger this fallback.
  Overriding one or more coordinates
  costs four scratch bytes per source scalar for the unkerned advance at
  a wrap or ellipsis. [Instrument Sans tests](../../crates/inuit-abi/tests/rtl_marks.rs#L63)
  compare the resulting widths and pixels with the shaped host. The variable form
  of the macOS system font has outlines that the font reader does not open, so
  the host takes the next font with readable outlines. A host that brings no
  serif font draws a serif family with its sans font.
- **The work is committed in steps and pushed to `main` as it lands.** The
  owner's words on record ask for work to be committed and pushed logically;
  the repository was created at the owner's request.
