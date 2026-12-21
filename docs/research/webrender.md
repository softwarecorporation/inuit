# WebRender: what survives a scroll

When a list moves under a fixed title, two questions have different answers.
Which rows must be painted again? Which pixels of this window buffer are
wrong? Firefox can reuse a picture of the rows and still have to redraw the
whole window. Inuit should keep those decisions separate too.

## Sources and scope

I read individual files through GitHub's raw endpoint on 2026-12-21 at
[mozilla-firefox/firefox `b939e73496e2026018d430e0a2f0a06819ab25b7`](https://github.com/mozilla-firefox/firefox/tree/b939e73496e2026018d430e0a2f0a06819ab25b7/gfx/wr).
Line references without a prefix start in
[gfx/wr/webrender/src](https://github.com/mozilla-firefox/firefox/tree/b939e73496e2026018d430e0a2f0a06819ab25b7/gfx/wr/webrender/src).
`api/`, `swgl/` and `wrench/` stand for `gfx/wr/webrender_api/src/`,
`gfx/wr/swgl/` and `gfx/wr/wrench/`. The two C++ host files are in
[gfx/webrender_bindings](https://github.com/mozilla-firefox/firefox/tree/b939e73496e2026018d430e0a2f0a06819ab25b7/gfx/webrender_bindings).
Inuit references use `07d5830`.

This is a production renderer: Firefox and Servo use it. The Firefox tree
is upstream of the Servo mirror (`gfx/wr/README.md:5–16`). The manifests
say WebRender 0.62.0 and SWGL 0.1.0, both MPL-2.0
(`gfx/wr/webrender/Cargo.toml:1–5`, `swgl/Cargo.toml:1–4`). That licence is
outside Inuit's list (`AGENTS.md`, Rules). The lessons below are designs to
implement independently.

## From a rectangle to the window

1. The display list builder records a rectangle item. Scene building reads
   its spatial and clip IDs. A transparent checkerboard background can
   mark a cache boundary even though it draws nothing. A primitive joins
   the open stacking context or, at the top level, the tile cache builder.
   The resulting pictures become roots of the picture graph
   (`api/display_list.rs:1512–1569`, `scene_building.rs:1372–1395,1706–1740,575–603`).
2. For a frame, WebRender visits visible content with a clip root for the
   slice, prepares pictures and finishes a graph of render tasks. In a
   picture task it translates the dirty rectangle into target coordinates,
   intersects it with the target and walks the commands and segments to
   build batches (`frame_builder.rs:517–562,674–734,849–859,1344–1396`).
3. A batch needs matching shader kind, blend mode and readback source, and
   compatible textures. For ordinary transparent draws the backward search
   stops at an incompatible batch that overlaps the new draw. Two labels
   can therefore share a draw across an unrelated icon, but not across a
   translucent panel that covers the second label (`batch.rs:204–229,349–390`).
4. The renderer splits batches to fit the instance buffer. One path writes
   instances and draws six indices per instance; the GL device calls
   `draw_elements_instanced`. There is also a path that repeats the data
   four times when instancing is disabled (`renderer/mod.rs:2322–2368`,
   `device/gl.rs:3782–3805`).
5. In Firefox's OpenGL window path `BeginFrame` makes the context current
   and binds the default framebuffer. `wr_renderer_render` receives the
   buffer age. `EndFrame` takes dirty rectangles, clamps and flips their
   coordinates for `SetDamage` when applicable and calls `SwapBuffers`
   (`RendererOGL.cpp:210–223,260–269,317–322`, `RenderCompositorOGL.cpp:58–92`).
   This trace ends at the swap. It does not establish scanout time or cover
   every Firefox compositor. See [presentation](presentation.md) for the
   distinction between submission, reuse and display.

## What one primitive costs

The small number in the scene and the small number in a draw call measure
different things. These are source sizes, excluding capacity, textures,
padding between allocations and the resources addressed by the records.

| Representation | Bytes | Where the rest lives |
| --- | ---: | --- |
| Scene instance on a 64-bit target | 20 | The size test expects 16 for the kind; the instance also names a clip node. The kind refers to separate primitive data (`prim_store/mod.rs:350–360,1021–1033`). |
| One quad instance | 16 | Two addresses, four packed flag and index bytes, and the destination task (`gpu_types.rs:229–231,603–626`). |
| Quad integer block | 16 | Transform, depth and two pattern inputs (`gpu_types.rs:628–645`). |
| Quad floating-point blocks | 80 | Five blocks: clipped bounds, pattern rectangle, source task, scale and offset, premultiplied colour (`gpu_types.rs:647–671`). |
| Optional direct rounded clip or one segment | 32 each | Two more blocks for each such entry (`gpu_types.rs:673–712`). |

Each GPU block holds four 32-bit values (`renderer/gpu_buffer.rs:55–69`).
One instance with a private header and five private float blocks thus
describes 112 bytes before optional data. This is an example, not a cost
per display item: several parts can address the same data
(`quad.rs:2898–2915,2965–2975,3004–3058`). A glyph uses the same four-word
instance width differently: a header index, clip task, flags with a glyph
index and an address for texture coordinates (`gpu_types.rs:513–560`).

Inuit's [record](../../crates/inuit-scene/src/lib.rs#L40-L67) already uses
all 16 words. Its rectangle, clip and details are inline. A host can gather
record indices for a batch without replacing that format. Charging only
for the index would hide the memory needed to keep the records alive.

## Picture caching follows the content

A slice is a run of content that WebRender can cache together. Explicit
barriers divide the primary slices. Within them, the builder considers
changes of scroll root. A small scrolling field may stay in its parent's
slice. A fixed item above moving content may warrant a separate slice,
but a moving clip can defeat the saving (`tile_cache/slice_builder.rs:184–197,304–365`).

The cache converts device tile dimensions to picture units using raster
scale. It maps the screen into picture space, adds **one tile height above
and below**, intersects with the picture and rounds out to tile indices.
On resize it takes matching `(x, y)` entries from the old map and boxes a
new tile only on a miss. Dropping old tiles can invalidate the damage
report (`tile_cache/mod.rs:1653–1696,3599–3616`).

For example, suppose rows of tiles 4 through 6 exactly fill the screen
and there is content on both sides. The retained range is 3 through 7.
After scrolling down one tile it is 4 through 8. Tile 4 can still supply
pixels if the user reverses direction. Tile 7 may need its first paint:
retention is not prepainting. Invisible tiles skip dependency collection,
and visible tiles can lose their backing (`tile_cache/mod.rs:437–456,470–475,1080–1145`).

### A changed row

The cache swaps the previous and current descriptors and bins primitives
in a quadtree. Each leaf compares its two **ordered** lists. A changed
count dirties the leaf. Otherwise the first unequal pair does. The result
for a pair of indices can serve several leaves. Dirty leaf rectangles
accumulate into one bounding rectangle, so two distant changes may also
repaint the gap (`invalidation/cached_surface.rs:75–96,214–245`,
`invalidation/quadtree.rs:370–437`).

Equality includes primitive identity, quantized raster corners, coverage
corners and dependencies. A clip has identity and geometry. An image has
a key and generation. Opacity and colour can change independently of the
geometry (`invalidation/compare.rs:62–103,140–235`). Changing the picture
scale or valid area can invalidate a whole tile. Without partial updates
an invalid tile gets its full local rectangle
(`invalidation/cached_surface.rs:260–283`, `tile_cache/mod.rs:594–621`).

Valid tiles skip the raster work. Invalid ones contribute to the dirty
region even when a background colour suffices without allocating a texture.
The picture pushes the region to cull and clip descendants
(`picture.rs:1888–1917,847–858`). Compare Inuit's
[repaint](../../crates/inuit-soft/src/lib.rs#L100-L134): it counts every `IMAGE`
as damage because the pixels behind an unchanged record can change. It
assumes stable mask pages for glyphs.
A page generation would allow a stronger comparison if every writer advanced it.

### A changed window buffer

The window path maps tile damage to device coordinates and clips it to
the framebuffer. It reports **this frame's change** to the client, but
renders the union with changes the acquired buffer missed. A buffer of age
one needs no history. Age two adds the previous change. Four stored rectangles
cover ages through five; unknown or older buffers need the full target.
Invalid damage information or a forced redraw also defeats the optimization
(`renderer/mod.rs:640–683,4813–4837`, `renderer/composite.rs:1472–1553`).
The compositor intersects tile coverage with the partial clip
(`renderer/composite.rs:1177–1191`).

Thus a caret that moved twice since this buffer was used needs the old
caret erased too. A correct test rotates three buffers and compares each
result with a fresh full redraw, including the first use of each buffer.

## One rounded ancestor, many children

Each instance names the start of its path up the clip tree. Children can
share the ancestor without copying its radii into each draw
(`prim_store/mod.rs:357–360`, `clip.rs:126–143,227–241`). For an ordinary
rounded inclusion clip, a box safely inside passes, a disjoint box fails,
and intersecting bounds that cannot prove containment get a partial result.
The chain builder drops accepted clips, rejects the draw on failure and
keeps the partial nodes. A rectangle in the same coordinate system can use
bounds alone (`clip.rs:1959–2010,2312–2329`).

Sharing a node does not guarantee one mask texture. The quad path can
apply a uniform circular radius in the shader under its strategy checks
(`quad.rs:235–249,1650–1669`, `gpu_types.rs:693–712`). Hit testing separately
transforms the point and checks ancestor regions (`hit_test.rs:360–415`).
For Inuit, preserve the [clip intersection](clipping.md) for a row's icons,
glyphs and tap targets alike. A rounded fill on the parent cannot do that.

## A filter can need clean pixels

Scene building puts a capture placeholder behind a filter chain. It checks
that capture and output share the clip stack so they cannot disappear
independently. At frame time, lower slices sampled by a capture draw
bottom-up before the local background. A source with a task adds its
rectangle to the dirty region **even on clean tiles**
(`scene_building.rs:2628–2689`, `picture.rs:847–858,1682–1710`).

There is a separate inline readback path. A quad pattern can request the
current task as source. Before the batch, the renderer intersects the
wanted region with the available backdrop and blits to a texture. A dummy
readback relies on the cleared transparent target. This operation need
not transfer pixels to the CPU (`batch.rs:950–961`,
`renderer/mod.rs:3063–3071,2374–2468`). A filter's source, its destination
and the part of the window to repair are three different rectangles.

## Text, input and tests without a screen

`push_text` receives positioned glyphs, splits long runs and interns them
relative to the run origin. Preparation forms device glyph keys and asks
the resource cache for glyphs (`api/display_list.rs:1852–1930`,
`prim_store/text_run.rs:575–601`). A client can record a separate hit-test
item (`api/display_list.rs:1597–1614`). Neither call provides field editing
or an input method. See [text input](text-input.md) for the logical text
and composition state Inuit must retain above the painter.

SWGL implements software OpenGL. Its single-threaded rasterizer shades a
quad with four vertex lanes and works along spans four pixels at a time.
A shader can handle a whole span to avoid repeated packing and branching
(`swgl/README.md:3–9,39–60`). This removes the GPU requirement, but SWGL's
C++ buffers and textures call `realloc` (`swgl/src/gl.cc:323–335,508–546`).
WebRender also uses boxed tiles, maps and frame vectors
(`tile_cache/mod.rs:3599–3616`, `gpu_types.rs:433–445`). I found no
allocator-free guest path in these implementations.

`wrench` can create an SWGL context or load headless GL functions. Its
OSMesa path binds memory as the target. The headless `png` command feeds
a YAML frame to the renderer, waits for notification, renders, reads RGBA8
and saves with vertical flipping and cropping enabled
(`wrench/src/main.rs:104–163,368–376,1402–1423,1486–1490`,
`wrench/src/png.rs:80–113`). Reference tests pair an example and a reference
frame (`wrench/README.md:20–26`). For Inuit, fix the fonts and dimensions
and compare uncropped frames so an erroneous outer edge cannot disappear.

I did not build Firefox, run wrench, measure memory or verify driver behaviour.
These sizes describe the cited representations, not transfer rates.

## What Inuit should take, in order

1. **Milestones 3 and 7:** track damage per returned buffer. Keep a bounded
   history and repaint fully whenever the buffer's history is missing.
2. **Milestones 5 and 7:** start with ordered record ranges and page generations
   in caller-owned storage. Drop optional cache entries on exhaustion. If
   required scene storage is short, return an explicit error.
3. **Milestone 6:** share rounded ancestors by checked indices in a parallel
   clip table. Test the same corner in hit testing and both painters. A
   guest that needs the table must receive it through an agreed interface.
4. **Milestones 6 and 7:** separate fixed and scrolling content only where
   reuse pays for the tiles. Test a reversal, a changed image at the same
   address and a filter over a clean row against full headless redraws.

## What Inuit should avoid

1. **Milestone 5:** do not import SWGL, a growing tile map or device addresses
   into Space's [caller-owned scene](../design/architecture.md#the-parts).
2. **Milestone 6:** do not clip a filter's input to its output damage or
   substitute a parent's bounding box for its rounded corners.
3. **Milestone 7:** do not reorder overlapping transparent draws to save a
   batch or infer that unchanged tile pixels mean an unchanged window.
