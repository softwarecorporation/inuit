# The interface of a guest

A guest that is not written in Rust calls Inuit through C functions. This
document publishes what a guest needs to call them: the version, the size and
place of every field, and how much stack and working memory to lend. The test
`crates/inuit-abi/tests/layout.rs` checks the sizes and the places against the
code, so this document cannot drift from it without a test failing.

## Version

The interface is version 1. A change that a guest must notice, such as a field
that moves or a function that takes more, makes a version 2. A function that is
added leaves version 1 as it is.

## The functions

They take their arguments as a program compiled for System V AMD64 does:
the first argument in RDI, the second in RSI, and the code of the result in EAX.

| Function | RDI | RSI | What it does |
| --- | --- | --- | --- |
| `inuit_render` | `RenderRequest` | `RenderReport` | Draws a screen with the processor. |
| `inuit_export_scene` | `RenderRequest` | `SceneExport` | Reads and lays a screen out, and describes its scene. `pixels` and `stride` are not read. |
| `inuit_paint` | `PaintRequest` | optional `uint32_t *` result | Replays records without temporary storage. |
| `inuit_paint_with_scratch` | `PaintRequest` | same result | Replays records with writable bytes in RDX and their `uint32_t` length in ECX. |
| `inuit_edit` | `EditRequest` | `EditReport` | Changes the text of one field as the keyboard would. |
| `inuit_render_cached` | `RenderRequest` | `RenderReport` | Draws a screen as `inuit_render` does, and keeps what a later frame can use in a cache the caller owns, given in RDX. [`guest-cache.md`](guest-cache.md) describes it. |
| `inuit_controls` | `RenderRequest` | `ControlExport` | Describes the controls. EDX holds the focused ID. |
| `inuit_action_at` | `RenderRequest` | `ActionReport` | RDX points to the tap's x and y as two single-precision device coordinates. |
| `inuit_focus_next` | `RenderRequest` | `FocusReport` | EDX holds the current ID, ECX the direction and R8D the scope. |
| `inuit_key` | `KeyRequest` | `KeyReport` | Reports one key and edits at most one field. |

The codes are `OK` 0, `INVALID` 1, `BAD_DOCUMENT` 2, `UNSUPPORTED` 3, `NO_ROOM` 4
and `BAD_FONT` 5. Nothing unwinds, and nothing is allocated: a call that runs
out of working memory returns `NO_ROOM` and says how much it needed.

## The structures

Every structure has the layout of a C structure with the default packing of
System V AMD64. Each field is at the offset named, in bytes from the start.

`RenderRequest` is 88 bytes, aligned to 8.

| Offset | Field | Type |
| --- | --- | --- |
| 0 | `view_ir` | pointer to the View IR, as JSON |
| 8 | `view_ir_len` | `uint32_t` |
| 16 | `context` | pointer to the JSON object that binds the screen, or null |
| 24 | `context_len` | `uint32_t` |
| 28 | `width`, `height` | two `float`, in points |
| 36 | `scale` | `float`, device pixels per point |
| 40 | `font` | pointer to a TrueType or OpenType font file |
| 48 | `font_len` | `uint32_t` |
| 52 | `font_index` | `uint32_t`, the face to draw with |
| 56 | `scratch` | pointer to the working memory |
| 64 | `scratch_len` | `uint32_t` |
| 72 | `pixels` | pointer to the pixels |
| 80 | `stride` | `uint32_t`, the bytes from one row to the next |

`RenderReport` is 20 bytes, aligned to 4: `code` at 0, `node` at 4, `needed`
at 8, `records` at 12 and `warnings` at 16, each a `uint32_t`.

`SceneExport` is 68 bytes, aligned to 4.

| Offset | Field | Type |
| --- | --- | --- |
| 0 | `size` | `uint32_t`, 68 |
| 4 | `version` | `uint32_t`, 1 for draws alone, 2 with effects only, 3 with rounded clips, 4 with isolated groups, 5 with transforms, 6 with meshes |
| 8 | `code` | `uint32_t` |
| 12 | `node` | `uint32_t`, the position of the node that was refused |
| 16 | `needed` | `uint32_t`, the working memory needed when the code is `NO_ROOM` |
| 20 | `width`, `height` | two `uint32_t`, in device pixels |
| 28 | `scale` | `float` |
| 32 | `records` | `uint32_t`, how many records there are |
| 36 | `record_offset` | `uint32_t` |
| 40 | `record_size` | `uint32_t`, 64 |
| 44 | `masks` | `uint32_t`, how many pages of glyph masks there are |
| 48 | `pictures` | `uint32_t`, how many pages of pictures there are |
| 52 | `page_offset` | `uint32_t`, where the first page description is |
| 56 | `page_size` | `uint32_t`, 32 |
| 60 | `used` | `uint32_t`, how many bytes of working memory the scene used |
| 64 | `warnings` | `uint32_t` |

`PageExport` is 32 bytes, aligned to 4: `format` at 0, `width` at 4, `height` at
8, `stride` at 12, `offset` at 16, `length` at 20, and two unused `uint32_t` at
24 and 28. `format` is 1 for a page of glyph masks, one byte of coverage per
pixel, and 2 for a picture, red, green, blue and alpha per pixel.
The byte stride includes any padding after each row. Replay requires at
least one full row per stride and `stride * height` bytes per page. Missing
page references and formats in the wrong partition return `INVALID` before
the first draw.

`PaintRequest` is 72 bytes, aligned to 8.

| Offset | Field | Type |
| --- | --- | --- |
| 0 | `records` | pointer to the records, 64 bytes each |
| 8 | `records_len` | `uint32_t`, in bytes |
| 16 | `pages` | pointer to the page descriptions, the masks first and then the pictures |
| 24 | `masks` | `uint32_t` |
| 28 | `pictures` | `uint32_t` |
| 32 | `base` | pointer to the bytes the offsets of the pages count from |
| 40 | `base_len` | `uint32_t` |
| 48 | `pixels` | pointer to the pixels |
| 56 | `stride` | `uint32_t` |
| 60 | `width`, `height` | two `uint32_t`, in pixels |

`EditRequest` is 56 bytes, aligned to 8: `text` (a pointer) at 0, `text_len` at
8, `caret` at 12, `anchor` at 16, `op` at 20, `inserted` (a pointer) at 24,
`inserted_len` at 32, `extend` at 36, `out` (a pointer) at 40 and `out_len` at
48. `EditReport` is 16 bytes, aligned to 4: `code`, `needed`, `caret` and
`anchor`, each a `uint32_t`.

`inuit_edit` works in logical text order. Operations 1–8 are insert, delete
backward, delete forward, move backward, move forward, move to start, move to
end and select all. A step crosses one extended grapheme cluster (Unicode
UAX #29). Set `extend` to 1 to keep the anchor on a move, 0 otherwise.
The editor rounds each incoming offset down to a grapheme boundary, clamping
past the end. A deletion removes the selection or, if the supplied offsets
are equal, one adjacent grapheme. If an edit joins clusters across the edit
point, deletion leaves the caret before the joined cluster and insertion
leaves it after. Neither operation normalizes the UTF-8 bytes.

## Perspective meshes

A MESH draw selects version 6, even inside a transformed group. A scene
without one keeps its version from 1 through 5. The descriptor stays 68 bytes.
Walk backwards over 64-byte slots starting with 5 (effect), 6 (clip) or 10
(triangle) to find the shared table. Count those slots in `records` but never
draw them. Each record contains sixteen 32-bit words:

| Words | MESH draw | TRIANGLE table slot |
| --- | --- | --- |
| 0 | 9 plus the one-based clip index shifted left eight bits | 10 with no high bits |
| 1 | First zero-based slot in the shared table | Opaque `0xRRGGBBAA` |
| 2–5 | Box x, y, width, height | Ax, Ay, Az, Bx |
| 6–9 | Rectangular clip x, y, width, height | By, Bz, Cx, Cy |
| 10–13 | Focal factor, near, far, count | Cz, object ID bits, zero, zero |
| 14 | Camera kind 1, perspective | Shape kind 1, triangle |
| 15 | Uniform corner radius | Zero |

Coordinates, camera parameters, count and radius are finite binary32 values.
Box dimensions and focal factor must be positive. Clip dimensions and
radius must be nonnegative. The planes satisfy `0 < near < far`. Vertex
coordinates and camera parameters have magnitude at most 4096. The count
is an integer from 1 through 64 naming consecutive triangle slots wholly
inside the table. The object ID is a nonzero `uint32_t`. Reserved words
have all bits clear.

The [validator](../../crates/inuit-scene/src/lib.rs) checks even unreferenced
slots. Unknown camera or shape kinds return `UNSUPPORTED` with the kind in
`SceneExport.node` or the paint count output. Bad fields or ranges return
`INVALID`. Both errors precede any offsets or pixels. The mesh needs 64
bytes for its draw plus 64 per triangle. Short space returns `NO_ROOM`.

At each pixel centre, apply the enclosing inverse map and test the rounded
box and clip chain. Keep the nearest two-sided face between the inclusive
planes. Earlier slots win ties. Leave uncovered pixels alone. Depth does
not carry over to the next draw. [Replay and picking](architecture.md#perspective-inside-one-box)
use the same ray and depth test.

## Transformed groups

Version 5 adds BEGIN kind 2. The descriptor and record sizes do not change.
Save the parent's mapping at every BEGIN. Kind 1 inherits it. Kind 2 replaces
it with an absolute inverse, including all enclosing turns and scales. Start
with identity and restore the saved mapping at END, before testing the
BEGIN's rectangular and rounded clips. Filter in device pixels, over the
full target for transformed layers. The version 4 opacity and depth rules apply.

| BEGIN words | Kind 2 |
| --- | --- |
| 0, 1 | Operation 7 plus the parent clip index shifted left 8, then 2 |
| 2–5 | `a, b, c, d` as binary32 |
| 6–9 | Rectangular clip in the parent's space |
| 10–13 | `tx, ty` as binary32, then two zero words |
| 14, 15 | Unsigned blur radius and binary32 opacity |

At device pixel centre `(x,y)`, use `((a*x + b*y) + tx, (c*x + d*y) + ty)`
for every child draw and local clip. Round each operation to binary32 without
contraction. Sample the containing texel with half-open bounds. Evaluate the
signed box distance and its outward normal `(nx,ny)` locally. Divide distance
(including any border inset) by `hypot(a*nx + c*ny, b*nx + d*ny)` before
computing coverage. See [the normal at corners](architecture.md#a-stretched-edge-still-fades-over-one-device-pixel).
Reject nonfinite coefficients, offsets or inverses, zero determinant and
nonzero reserved words as `INVALID`. Refuse unknown kinds as `UNSUPPORTED`
with their number before publishing offsets or writing pixels.

## Isolated groups

Scenes with groups but no transforms or meshes use version 4. Keep the 68-byte descriptor, 64-byte
records and optional version 3 table suffix. Read the low byte of word 0
before culling a draw. Operation 7 pushes a transparent premultiplied BGRA8
layer. Operation 8 pops it; its other words and high bits are zero.
Reserved words in group and clip records must have all bits clear. For
example, a caller that writes −0 (`0x80000000`) there gets `INVALID`
before [replay writes any pixels](../../crates/inuit-abi/tests/scene.rs).

| Begin words | Meaning |
| --- | --- |
| 0 | 7 with the inherited one-based rounded clip index shifted left eight bits |
| 1 | 1 for isolated source-over |
| 2–5 | Viewport x, y, width, height as floats in device pixels |
| 6–9 | Inherited rectangular clip in the same units |
| 10–13 | Zero |
| 14 | Unsigned box radius in device pixels, 0–64 |
| 15 | Finite float opacity in [0,1] |

At pop, filter the group's own pixels before applying either inherited clip.
The producer puts those clips on BEGIN alone for a blur. Draws and clip
chains inside the layer start over at the group's own clipping box.
For positive radius r repeat a horizontal pass followed by a vertical pass
three times. For each premultiplied channel sum the 2r+1 samples centred on
the pixel, counting samples beyond the BEGIN viewport as zero on every
pass, even when the target is larger. Round the viewport out to whole
pixels and intersect it with the target. Store the integer
quotient (sum + r) / (2r + 1) after each pass. Then test both inherited clips
at the pixel centre. Multiply each
premultiplied channel including alpha by opacity and round to nearest
(halves up). Add the saved channel scaled by (255 − scaled alpha) / 255,
rounded to nearest. The parent may itself be a layer. The outer target's
fourth byte remains unused. Validate the entire stream first: unmatched
markers, more than eight open groups or invalid fields give `INVALID`.
Unknown kinds give `UNSUPPORTED` with the number in `SceneExport.node` or
the second argument of `inuit_paint`. No offsets or pixels are written.
Nested nonzero radii are invalid. The View IR reader instead warns and drops
the inner or oversized blur, or both effects of a ninth group, keeping its draws.

Both paint calls return the record count through RSI on `OK`, the offending
number on `UNSUPPORTED`, or the required scratch bytes on `NO_ROOM`. The last
two cases change no pixels. `inuit_paint` supplies null and zero. For the new
call lend a separate buffer, disjoint from the request, result and all other
buffers. Null is valid only with length zero. An unfiltered scene needs no scratch. For
the largest positive radius r, 4 × (64 + 6r) × (65 + 6r) bytes always
suffice, at most 804,608. Without transforms, `NO_ROOM` can report a
smaller requirement based on the largest [viewport-limited tile](architecture.md#bounded-effects).
`inuit_render` and `inuit_render_cached` take these bytes from their arena.
Both use spare arena bytes for wider opacity bands, as does a replay with
extra scratch. `inuit_paint` can still draw
opacity at every supported depth with no loan.

With eight groups around a 448 × 448 red box, the freestanding x86_64
release payload (rustc 1.101.0, QEMU) reached these depths in bytes:

| Inauguration | `inuit_paint`, no scratch | `inuit_paint_with_scratch`, outer radius 64 |
| --- | ---: | ---: |
| off | 12,216 | 12,632 |
| required | 14,048 | 14,464 |

The central 64 × 64 and 65 × 65 output clips both used a 448 × 448
input and exactly 804,608 bytes of scratch. The probe filled a separate
64 KiB stack with `0xa5`, repeated with `0x5a` and measured the deepest
changed byte, including the return address. These are observations for
this build and scene, not limits. The earlier arm64 macOS full-frame
probe reached 10,840 and 11,256 bytes on a 512 KiB stack. Both probes
verified centre red 26 after eight applications of 0.75. See
`tests/group_stack.rs` in `inuit-abi` for the macOS probe.

## Rounded clips

Version 3 keeps the 68-byte descriptor and 64-byte records. Walk backwards
from the end of the record span over slots whose first word is 5 (effect) or
6 (clip). Both kinds share one table in forward order. In each draw, use the
low eight bits of word 0 as the operation. Shift word 0 right by eight for a
**one-based** clip index into the table, zero for none. Operation 4 still
indexes the same table from zero in word 1. Without rounded clips the format
remains version 1 or 2 when there are no groups or meshes, with unchanged operation words.

| Clip words | Meaning |
| --- | --- |
| 0, 1 | Tag 6, then shape 1 (rounded rectangle) |
| 2–5 | Original ancestor `x, y, width, height`, floats in device pixels |
| 6–9 | Float radii, clockwise from top left |
| 10–13, 15 | Zero |
| 14 | One-based parent clip index, zero ends the chain |

Every nonzero parent must address an earlier clip. Positions must be finite,
sizes and radii finite and nonnegative. Reject invalid references, including
references to the wrong slot kind, with `INVALID`. Reject an unknown shape
with `UNSUPPORTED` and the shape number in `SceneExport.node` or the second
argument of `inuit_paint`, before publishing offsets or painting any pixels.

Test the pixel centre `p` against the draw's rectangular clip and **every**
ancestor in the chain. Each rectangle includes its top and left edges and
excludes its bottom and right edges. For each ancestor choose the radius of
the quadrant containing `p` (ties go right and down). Limit it to half the
shorter side. Clamp `p` on both axes to the rectangle inset by that radius
`r`, giving `c`. Keep the sample only if `dot(p-c, p-c) <= r*r`. Never
round the intersection rectangle. A rejected sample contributes nothing;
an accepted sample uses the draw's ordinary coverage and blending. This
binary rule applies no extra opacity to overlapping children or repeated arcs.

## Effect table

The C calls and 68-byte descriptor stay the same. Check `SceneExport.version`
before drawing. Version 1 has no table. In scene version 2, `records` counts
the draws and the table together. Starting at `record_offset + 64 * records`,
walk back one 64-byte slot at a time while its first word is 5, stopping at
`record_offset` at the latest. This suffix is the table, in forward order.
Do not draw it. Pass the entire span to `inuit_paint` (including the table).

All word indices below start at zero. Operation 4 uses word 1 as a zero-based
table index. Like a rectangle it has `x, y, width, height` in words 2–5,
the clip in 6–9, clockwise radii from top left in 10–13, border colour in
14 and border width in 15. Lengths are `float` in device pixels.

| Table words | Meaning |
| --- | --- |
| 0, 1 | Tag 5, then the effect number |
| 2–9 | Eight parameter words |
| 10–11 | Two one-based picture page numbers, zero for absent |
| 12–15 | Reserved, zero |

Effect 1 projects the pixel centre relative to the box origin onto the segment
`x0, y0, x1, y1` (four floats in words 2–5). Clamp the fraction to [0, 1],
using zero for coincident points. Interpolate each straight sRGB and alpha
channel of the `0xRRGGBBAA` colours in words 6 and 7, round to the nearest
byte, then apply ordinary rectangle coverage and blending. Words 8–15 are zero.

Effect 2 draws a shadow before its box. Words 2–4 are floats `dx, dy, blur`
in device pixels. Word 6 is `0xRRGGBBAA`. Word 5 and words 7–15 are zero.
The operation 4 rectangle already includes the offset and extends by `blur`
on all four sides. Do not add the offset again. Clip to the ancestors of
the box. The draw keeps the original corner radii and has no border.

Inset the draw rectangle by `blur`. At each pixel centre compute the signed
distance `d` to this rounded box, negative inside. Choose the corner radius
`r` by quadrant. With `q = abs(pixel - centre) - half_size + r`, the distance
is `length(max(q, 0)) + min(max(q.x, q.y), 0) - r`. For positive blur use
`t = clamp(0.5 - d / (2 * blur), 0, 1)` and coverage `t * t * (3 - 2 * t)`.
At zero blur use ordinary `clamp(0.5 - d, 0, 1)` coverage. Round coverage
times 255 to the nearest byte and blend the shadow colour once.

`inuit_paint` blends every record in whole bytes, and a guest that must match
it byte for byte follows the same rule. The effective alpha is
`coverage * alpha / 255`, rounded down, where `coverage` is the byte of
coverage of the pixel and `alpha` the byte of alpha of the colour. Each
channel of the pixel becomes `(colour * effective + under * (255 - effective)
+ 127) / 255`, rounded to the nearest byte. A coverage of 7 with an alpha of
204 gives an effective alpha of 5, not 6. Metal and Vulkan blend in floating
point and stay within the tolerance of the parity tests.

Effect 3 uses floats `cx, cy, radius` in words 2–4, relative to the box
origin in device pixels. Word 5 and words 8–15 are zero. Use the two colours
in words 6–7 and the interpolation, coverage and border of effect 1. The
fraction is `min(1, length(local_pixel_centre - (cx, cy)) / radius)` or
zero for a zero radius. Both radius and blur must be finite and nonnegative.

An unknown effect returns `UNSUPPORTED` with its number in `SceneExport.node`
or the second argument of `inuit_paint`, before publishing offsets or touching
pixels. An index outside the table returns `INVALID`. A short scratch buffer
returns `NO_ROOM` and `needed` as for ordinary draws. The replay test in
`crates/inuit-abi/tests/scene.rs` uses `examples/effects/clipped.v7.json`.

## Tap actions

`uint32_t inuit_action_at(const RenderRequest *request, ActionReport *out, const float point[2])`
lays out the screen without drawing or dispatching. Use the same request and
exclusive scratch as `inuit_controls`. Non-finite coordinates return `INVALID`.
The viewport excludes its right and bottom edges. A miss returns `OK` with
`handled` zero. An inline link wins over its enclosing button. A disabled
ancestor suppresses both. The [tap tests](../../crates/inuit-abi/tests/action_at.rs)
compare the key, path and resolved action with host events.

The [44-byte report](../../crates/inuit-abi/include/inuit_controls.h) holds
eleven `uint32_t` fields: `code`, refused `node`, `needed`, `handled`, then
offset and byte length pairs for key, path and action, followed by `used`.
Read the three UTF-8 strings only on `OK` with `handled` one. Offsets start
at **scratch byte zero**, without a text table. Copy before reusing scratch.
On `NO_ROOM` retry with at least `needed` bytes. No partial action is published.

## Controls and focus

The two optional queries use the [C header](../../crates/inuit-abi/include/inuit_controls.h):

```c
uint32_t inuit_controls(const RenderRequest *request, ControlExport *out, uint32_t focused);
uint32_t inuit_focus_next(const RenderRequest *request, FocusReport *out,
                         uint32_t current, uint32_t direction, uint32_t scope);
```

Both lay out the request without reading `pixels` or `stride`. Give each call
exclusive scratch and a separate writable output. Copy any strings and records
you need before reusing scratch, even for the next focus query. Read them only
on `OK`. On `NO_ROOM`, `needed` gives the next scratch capacity to try.

An ID is the index in the core's node array. Node 0 is the screen. Siblings
occupy consecutive slots; the last sibling's children are assigned slots
first. IDs survive layout changes, including scrolling, while the tree keeps
its shape. Discard them when nodes are inserted, removed or reordered. The
records themselves follow document order, visiting children before siblings.
`focused` and `current` use 0 for no focus. The caller supplies the focused
flag independently of the drawing context. Neither query handles a keystroke,
changes the screen or invokes an action.

`scope` includes the named node and its descendants, or the whole screen for
0. Direction 0 walks forward and 1 backward, skipping disabled and invisible
controls. With no current control the walk starts at the first or last eligible
control. At either boundary, or if the current ID is absent from the scope,
`OK` with `handled` and `id` both zero leaves the decision to the guest. An
unknown scope or direction returns `INVALID`.

For a rounded ancestor, bound the pixel centres that survive every ancestor
clip and report the enclosing whole pixels. If none survive, the control has
zero bounds, lacks the visible flag and cannot receive focus. Rectangular
clips alone preserve fractional bounds.

The [control reader](../../crates/inuit-abi/src/controls.rs) counts records
without computing their bounds. When writing a record it finds the first
visible row from the top, then scans from the bottom. Once it has both
vertical limits and has seen the full clipped width, no remaining row can
enlarge the box. Each row uses the same [Inauguration span](../../inaug/scene/viewport.in)
as the software painter. It falls back to point tests when the library is absent
or the span cannot represent a corner precisely. A [nested clipping test](../../crates/inuit-abi/tests/controls.rs)
checks the resulting boxes against individual pixel centres at four scales.

The default v1 export lists buttons and inputs only. All structures
align to 4 bytes. All fields are `uint32_t` except
the four `float` coordinates. Offsets and lengths count bytes.

| Structure | Offset | Fields in order |
| --- | --- | --- |
| `ControlExport` (44 bytes) | 0, 4 | `size` (44), `version` (1) |
| | 8, 12, 16 | `code`, `node` refused, `needed` |
| | 20, 24, 28 | `records` count, `record_offset` from scratch, `record_size` (64) |
| | 32, 36, 40 | `text_offset` from scratch, `text_len`, `used` scratch bytes |
| `ControlRecord` (64 bytes) | 0, 4 | `version` (1), `id` |
| | 8, 12, 16, 20 | `path_offset`, `path_len`, `key_offset`, `key_len` |
| | 24, 28, 32 | `role` (1 button, 2 input), `name_offset`, `name_len` |
| | 36 | `flags`: focused 1, disabled 2, pressed 4, visible 8, combined by bitwise OR |
| | 40, 44, 48, 52 | `x`, `y`, `w`, `h` in device pixels after ancestor and viewport clipping, all zero if invisible |
| | 56, 60 | `action_offset`, `action_len` (zero for no event) |
| `FocusReport` (20 bytes) | 0, 4, 8 | `code`, `node` refused, `needed` |
| | 12, 16 | `handled` (1 for a match), `id` of the match |

Each string starts at `scratch + text_offset + field_offset` and holds UTF-8
without a terminator. A label takes precedence over the joined, trimmed text
inside a button or the placeholder of an input. The key is the fallback.
An action is the resolved event string. Disabled buttons expose no event.
For a picker's radio buttons, flag 4 reports the selected option even when
the picker is disabled. It does not track a pointer held over another option.

For a [mesh button](../../crates/inuit-abi/tests/controls.rs), both control
versions report the enclosing whole pixels the button wins after projection,
ancestor clipping and depth testing within the mesh. If no pixels remain,
the bounds and visible bit are zero and focus traversal skips the button.
As with other controls, a later sibling outside the mesh does not change
these bounds.

### Reading accessibility records on a phone or in a guest

Use the same `inuit_controls` entry and the same 44-byte output. Request v2
by setting bit 31 of the focused ID. A node index cannot reach this bit
in a render arena whose byte length fits in `uint32_t`.

```c
ControlExport out;
uint32_t code = inuit_controls(request, &out, focused | INUIT_ACCESSIBILITY);
```

Check `code` first, then the
returned `version` and `record_size`: an older payload returns v1. Step by
`record_size`, not by the size of the common prefix. On `NO_ROOM` retry
with more scratch and the same flag. The output is never read as input.

`ControlRecordV2` is 136 bytes. Its first 64 bytes are `ControlRecord` with
version 2, two more numeric roles (3 image, 4 text), and two additional
flag bits (16 required, 32 invalid). Each string pair below uses the same
UTF-8 text block as `name`.

| Offset | Fields in order |
| --- | --- |
| 64, 68 | `role_offset`, `role_len` (optional semantic role, distinct from the numeric role) |
| 72, 76 | `form_name_offset`, `form_name_len` |
| 80, 84 | `input_type_offset`, `input_type_len` |
| 88, 92 | `value_offset`, `value_len` |
| 96, 100 | `min_offset`, `min_len` |
| 104, 108 | `max_offset`, `max_len` |
| 112, 116 | `step_offset`, `step_len` |
| 120, 124 | `html_for_offset`, `html_for_len` (original target string) |
| 128, 132 | `label_for`, `labelled_by` (target and label node IDs respectively, zero if absent) |

Use `name` for the resolved accessible name, including alternative text,
ARIA names and explicit labels. Match labels by node ID, not record index.
Read the input's displayed `value` separately: secure text stays masked and
a placeholder gives an empty value. Other nodes can carry a form value.
These records are a snapshot, not an editable copy of the field.

The reading order includes text, explicit labels, named images, buttons,
inputs and lists and list items with authored semantics. Crepus `ul` and `li`
with `required`, `aria-invalid` or `aria-label` normally report `list` or
`listitem`. A component override reports the role of what it renders. For example, a
plain container reports `group`, a scroll reports `list` and a button reports
`button`. An explicit role takes precedence. List metadata adds no keyboard stops.
Buttons derive a missing name from their descendants. A label group with
`htmlFor` and no name inherits a name only when its only child is a text node.
It trims that name and ignores blank text. The linked control uses the group's
name unless it has an explicit name. Other unnamed groups, lists
and items keep an empty name.
Decorative images and direct labels of buttons and inputs have no separate
record unless the text contains an inline link. The guest ABI reports that
text as a text record. The host reader exposes each link with its own action.
Nested titles and controls keep their records. Text and images add no keyboard
stops to `inuit_focus_next`, which still walks only controls. Use the visible
bit and clipped device-pixel bounds to place the accessible elements for the
current frame.

## Keys and committed text

Look up `inuit_key` in the manifest before using this optional v1 entry.
The [header](../../crates/inuit-abi/include/inuit_keys.h) declares:

```c
uint32_t inuit_key(const KeyRequest *request, KeyReport *report);
```

Space owns the seat, focus, scope, system shortcuts and dispatch. Pass one
event after deciding which field, if any, receives it. Version 1 needs no layout,
font or scratch. The report and field output must be writable, separate
from one another and from all inputs. All lengths and offsets count bytes.
Except for pointers and the line itself, the fields are `uint32_t`.

| Structure | Offset | Fields in order |
| --- | --- | --- |
| `KeyRequest` (96 bytes, alignment 8) | 0, 4, 8 | `size` (96), `version` (1), `phase` (1 down, 2 up, 3 repeat) |
| | 12, 16 | `usage_page`, `usage` (16-bit USB HID values) |
| | 20, 24, 28 | `kind` (1 named, 2 scalar), `logical`, `modifiers` |
| | 32, 36, 40, 48 | `commit_offset`, `commit_len`, `buffer` pointer, `buffer_len` |
| | 52, 56 | `focused` field ID and `capture` field ID, zero for none |
| | 60, 64, 68, 72 | `text_len`, `caret`, `anchor`, `text` pointer |
| | 80, 88 | `out` pointer and `out_len` |
| `MultilineKeyRequest` (104 bytes, alignment 8) | 0, 96 | `KeyRequest` with `size` 104 and `version` 2, then a `RenderRequest` pointer |
| `KeyReport` (176 bytes, alignment 4) | 0, 4, 8 | `size` (176), `version` (1), `code` |
| | 12, 16, 20, 24 | `handled`, `effect`, `suppress_text`, next `capture` |
| | 28, 32, 36, 40 | `op` as for `inuit_edit`, `needed`, `caret`, `anchor` |
| | 44, 48 | `line_len`, `line` (128 bytes) |

For a multiline field pass `&request.key` from a `MultilineKeyRequest`.
Supply the same screen, font, dimensions, context and exclusive scratch as
for rendering. `focused` is the input's node index. Enter inserts LF. Up and
Down lay out the bound text (which must match `text`) and choose the nearest
column on the adjacent row. For a secure field, pass the original UTF-8 text,
not the bullets. The guest checks it against the binding, moves among the
displayed bullets (one per UTF-16 unit) and returns byte offsets in the
original text at whole graphemes. Shift keeps the anchor. The unchanged v1 report
returns effect `EDIT`, operation 9 (Up) or 10 (Down), and no key line.
These two operations are reports only, not inputs to `inuit_edit`.

Name a logical key by its HID **keyboard page** number, independent of its
physical place: 4–57, 58–69 (F1–F12), 71, 74–83, 88 and 224–231. For
example, Escape is 41, Tab 43 and Space 44. Alternatively give a non-control
Unicode scalar. Modifier bits 0–3 mean left Ctrl, Shift, Alt and Meta, 4–7
the right ones in the same order, and 8–10 Caps, Num and Scroll Lock.
Unknown bits, invalid tags or scalars, and a commit outside the buffer,
invalid UTF-8 or control characters in a commit return `INVALID`.

Only `commit_len` bytes at `buffer + commit_offset` can supply text. Send
zero bytes for a dead key or during composition. An explicit commit can be
several scalars. Alt and AltGr (right Alt, even with synthetic Ctrl) allow
text. Other Ctrl chords and all Meta chords suppress it. Meta+A selects all,
Meta+arrows move to an end. Home and End go to the logical start and end
of the field, even in right-to-left text. Plain Left/Right move by a grapheme.
Shift keeps the anchor. `inuit_key` rejects offsets that are not UTF-8 scalar boundaries
before passing an edit to `inuit_edit`. Backspace and Delete stay logical.
For those keys, `inuit_key` first rounds both ends down to grapheme
boundaries, as a host field does. If they meet, the key deletes the
adjacent grapheme. A direct `inuit_edit` call still uses the supplied
offsets to decide whether the original selection was empty.
For plain or Shift+Left/Right, layout and editing use the first strong
character outside directional isolates in the first paragraph.
R or AL makes Left advance and Right retreat; L or no strong
character gives the reverse. `op` reports the resulting logical operation.
This is one direction per field. The guest places plain single-line Hebrew
fields and isolated right-to-left letters from the right, keeping ASCII
numbers in reading order. The caret and selection use the same visual cells
as the ink. Unicode directional controls keep their byte offsets without
drawing a glyph or adding width. A leading right-to-left or Arabic letter
mark sets the outer edges of an ASCII alphanumeric run without reversing it.
An unclamped single-line field also places one unmarked Hebrew word and
one ASCII Latin word separated by a space, in either order. At the run
boundaries the paragraph direction decides the caret and click position.
A snapshot keeps the glyphs but rebuilds those cells when the caret moves.
More complex mixed scripts, punctuation and Arabic joining still need host
shaping. Mark positions can differ from the host.

The build host derives the direction table from `unicode-bidi` so the guest
does not link its allocator-dependent code.

After `cargo build -p inuit-abi --release --target x86_64-unknown-none`, run
`python3 crates/inuit-abi/tests/guest/qemu/graphemes.py target` with clang, rust-lld,
NASM and QEMU. Substitute your target directory for `target` if different.
The probe calls both freestanding entries with a decomposed é,
an emoji with skin tone, a flag, a ZWJ family and marked Arabic and Hebrew
letters. Their first graphemes end at bytes 3, 8, 8, 25, 4 and 4 respectively.
Run `cargo test -p inuit-abi --test selection_qemu -- --ignored --nocapture`
to compare the guest pixels and caret column against the shaped host in
wide and narrow fields. The same command boots cold renders of two links
under 21 parents, a clamped Hebrew field under 21 and a mixed-direction
field under 22. An unmapped page below the 64 KiB render stack traps
overflow. The Hebrew test removes the ellipsis from a variable font to
exercise the three-dot fallback in a right-to-left row.
The mixed-direction field identifies `ffi`
and `ffl` by looking up the font's `ff` substitution without laying out a
second run. Set `INUIT_RTL_FONT` to DejaVu Sans if it is not
installed at `/usr/share/fonts/truetype/dejavu/DejaVuSans.ttf`.

Read the result only on `OK`, except that `NO_ROOM` gives the required
capacity in `needed`. Lend the old length plus the commit length for an
insert, otherwise the old length. Use a non-null output even for an empty
edit. `handled` is 1 for a local edit, capture or Escape cancellation.
`suppress_text` is independent: if 1, **do not insert text again**, even
for an unhandled shortcut. `effect` is 0 for nothing, 1 for a report only,
2 for an edit (take `needed` bytes from `out` and the new selection), 3 for
capture and 4 for Escape cancellation. Read a nonempty UTF-8 JSON line
before applying an edit, without a newline or terminator. Space adds field
identity and a change ID when reporting a text change. Tab is reported for
Space to route, never traversed here.

To arm capture, set `capture` to the focused field's nonzero ID. Keep the
returned ID on success and clear it immediately on blur. A mismatched ID
expires before dispatch. Modifier lines leave capture armed. Repeats and
releases cannot take it. The first other down reports its chord, clears
capture and edits nothing, even on Escape.

`tests/keys.rs` compares the window's `ScreenFrames` callback lines with
the guest stream, dropping only the caller-owned change ID, key and path.
`cargo test -p inuit-abi --test keys` runs this comparison and checks the
same six lines against literals. Only tests depend on the window crates.

## Units

Lengths in the records and in the pages are in device pixels as 32-bit floats.
The origin of the screen is its top left corner, and y grows downwards. A
colour is `0xRRGGBBAA`, with an alpha that is not multiplied in. A pixel of the
output is four bytes: blue, green, red and an unused byte. Positions in the
text of a field are UTF-8 byte offsets. Both edit reports give grapheme boundaries.

## Stack

Version 1 of `inuit_key` needs no screen traversal. The following key measurements predate
grapheme editing. In the `x86_64-unknown-none` release
payload built with rustc 1.98.1, the deepest write for one flat field was
560 bytes below the stack top, including the return address. A probe built
for that target called the relocated payload under Rosetta on macOS. It
switched to a 128 KiB stack before the call. Filling it with `0x5a` and
then `0xa5` gave the same depths: 360 bytes for a modifier, 448 for
Shift+Tab, Ctrl+Space, Shift+Meta+K, Shift+Left and Escape cancellation,
480 for capturing Shift+Meta+К (Cyrillic), and 560 for AltGr, a multi-scalar
commit and Backspace.

On arm64 macOS with rustc 1.98.1,
the release build touched at most 536 bytes for one flat field. Shift+Tab,
Ctrl+Space, Shift+Meta+K and Shift+Left touched 496 bytes each, a modifier
400, and AltGr, a multi-scalar commit and Backspace 536 each. Run
`cargo test --release -p inuit-abi --test keys flat_field_watermark -- --nocapture`
to fill an alternate stack with `0xa5` and measure the deepest changed byte.
This measures writes, not untouched reservations or a guaranteed upper bound.

A guest lends the stack out of its own. On a 64-bit target with hardware
floating point, in a release build, the least stack that drew and exported the
companion screen, the keycap, the fixture under `examples/scene` and a screen
nested 22 levels deep was 20,480 bytes, and 16,384 bytes overflowed. The
reader refuses a document nested deeper than 48 levels, and the lowering calls
itself for the children of a node, so a screen nested more deeply needs more
stack. A plain font face with its 512 cached pairs took 6,824 bytes in the
Linux x86_64 release build.

Lend the freestanding x86_64 renderer 64 KiB of stack. It does floating point
in software. In a QEMU release build with rustc 1.100.1 and Inauguration
0.9.322, drawing a picture inside 22 clipped columns on a 128 × 24 screen
touched 39,864 bytes for `inuit_render`, 43,072 for a cold `inuit_render_cached`
and 15,552 for a matching warm call. Placement borrows each node's style,
shares a frame with stack and wrapping-row layout and keeps only the pending
grid pass flags and span iterator while measuring children. A cold call with
22 nested one-column grids touched 51,384 bytes with a fraction track and
51,528 with an auto track. At the same depth, placing an acute and a
circumflex on `x` in Geist without a GPOS table touched 53,720 bytes cold.

Variable text reuses parsed font tables when it changes axes. Parsing again
at the leaf of 22 alternating grids and stacks needed 71,824 bytes even with
the smaller placement frames. Reusing the tables brought that cold call to
58,864 bytes without GPOS and 57,432 with it. The larger of the two left
6,672 bytes free. Two links with negative tracking under 21 parents touched
57,888 bytes without GPOS. Adding another parent exceeded the JSON depth limit.
In a selected single-line field under 22 parents, looking up the `ff` glyph
directly reduced cold stack use for `אב ffi ffl גד` from 65,128 to 57,864
bytes. The largest cold call across 768 field cases touched 59,056 bytes,
leaving 6,480 bytes for the caller if it shares the same stack.
These are observed writes with the input, working memory and cache outside
the stack, not upper bounds for other screens or builds.

`cargo run --release -p inuit-abi --example stack -- <bytes> [levels]`
measures the host separately. Append `controls` after `levels` to run just
the two control queries. On arm64 macOS with rustc 1.98.1, both `20480 0
controls` (controls, scene and keycap fixtures) and `20480 22 controls`
passed. Both overflowed at 16,384. These are requested thread stack sizes,
not exact high-water marks: the system rounds allocations to pages.

Measured again on 2026-12-22, on arm64 macOS with rustc 1.98.1 and in a release
build of `6dbadfe`, the least requested stack that drew and exported the
controls, the scene fixture and the keycap was 20,480 bytes, and for a screen
nested 22 levels deep it was 36,864 bytes. In `6dbadfe` with the switch, which
draws through Inauguration when its library is linked, the same screens needed
20,480 and 53,248 bytes: the frame of the function of the layout that places a node grows
from 1,376 to 1,792 bytes, because it calls other code where it computed
before. With `INUIT_INAUGURATION=off` it needed 20,480 and 36,864 bytes. So a
guest that draws with the Rust lends at least 36,864 bytes for such a screen,
and one that draws through Inauguration 53,248.

## Working memory

The working memory holds the tree, the layout, the records, the glyph masks
and the pages. Its size is the caller's choice. A call that needs more returns
`NO_ROOM` and says how much it needed at that moment, which is a lower bound:
the caller lends that much and calls again.

| Screen | Bytes used | With |
| --- | --- | --- |
| The keycap, 64 by 24 points at scale 1 | 30,700 | Geist |
| The fixture under `examples/scene`, 160 by 140 points at scale 1 | 49,988 | Geist |
| Previous companion fixture, 390 by 844 points at scale 2 | 748,600 | Geist |
| The launcher search of Space | 104,000 | as Space measured it |

Inside a guest every glyph mask is a page of its own, where a host packs them
into one page. The companion screen has 253 records and 82 pages there, and
most of its working memory is room that vectors took as they grew.

`inuit_export_scene` writes how much a screen used to `used`, and the test
`crates/inuit-abi/tests/stack.rs` keeps the stack small.

## What the functions never do

They reach nothing from outside: no symbol, no syscall, no device and no clock.
They write nothing in their own code or constants, so the payload can be
mapped read-only. They keep no pointer after a call returns, and every buffer
is the caller's. A scene that was exported lasts until the working memory is
used again.
