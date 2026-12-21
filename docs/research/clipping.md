# Rounded corners and nested overflow clips

Painting a rounded card and clipping its children are separate operations. For
example, a square photograph can cover a corner that the card's own fill left
transparent. A useful reference, not a claim about Crepus, is
[CSS Overflow §3.1.2](https://www.w3.org/TR/css-overflow-3/#corner-clipping):
with both axes hidden, the clip follows the radius adjusted to the padding edge.

## What reaches Inuit's renderers today

`overflowHidden` sets `style.clip` (`crates/inuit-core/src/lower.rs:818`).
Layout passes children an intersection of rectangles, and hit testing checks a
point against the node and its rectangular clip
(`crates/inuit-layout/src/lib.rs:54–66,433–468,648–690`). The scene gives a
background its own radii but sends only four coordinates for the inherited
clip (`crates/inuit-scene/src/lib.rs:49,144–171`). Software checks pixel
centres against that box; Metal discards fragments outside it **before** testing
the draw's own rounded shape or sampling a glyph or picture
(`crates/inuit-soft/src/lib.rs:116–141,162–175`;
`crates/inuit-gpu/src/metal.rs:94–128`). Neither clip encodes the card's arc.

There is a second, independent problem. Disjoint rectangles intersect to
`None` (`crates/inuit-core/src/math.rs:45–54`). Layout stores that result
unchanged (`crates/inuit-layout/src/lib.rs:327–330`), but scene emission reads
`None` as the whole target (`crates/inuit-scene/src/lib.rs:144–146`) and hit
testing treats it as unrestricted (`crates/inuit-layout/src/lib.rs:65–66`).
By inspection, two disjoint clipping ancestors can therefore reopen a subtree.
This was a source trace, and it was then repaired: a clip that does not meet
a box is now empty and not absent (`clipped` in `crates/inuit-layout/src/lib.rs`),
and the test `a_clip_that_does_not_meet_a_box_is_empty_and_not_absent` in
`crates/inuit-layout/tests/layout.rs` keeps it so.

## How other renderers carry the intersection

These are implementation references. The [Skia study](skia.md) covers its
BSD licence. The [drawing crates study](supporting-crates-drawing.md) covers
Vello (MIT or Apache-2.0) and WebRender (MPL-2.0). In particular, WebRender's
licence falls outside Inuit's dependency rules (`AGENTS.md:14`).

### Skia: save the clip, choose how to draw it later

[`save`](https://github.com/google/skia/blob/447225f280728e6e1a961ac21843dcf65d878441/include/core/SkCanvas.h#L587-L604)
and [`restore`](https://github.com/google/skia/blob/447225f280728e6e1a961ac21843dcf65d878441/include/core/SkCanvas.h#L890-L902)
scope the matrix and clip. Between them, the Boolean overload of
[`clipRRect`](https://github.com/google/skia/blob/447225f280728e6e1a961ac21843dcf65d878441/include/core/SkCanvas.h#L1088-L1097)
transforms the rounded rectangle and intersects it with the current clip.
Antialiasing is opt-in. Restoring before the next sibling keeps that sibling
outside the child's clip scope.

On the CPU, [`SkRasterClip`](https://github.com/google/skia/blob/447225f280728e6e1a961ac21843dcf65d878441/src/core/SkRasterClip.cpp#L181-L240)
turns the rounded rectangle into a path and can promote a binary region to an
antialiased clip. On the GPU, [Ganesh's clip stack](https://github.com/google/skia/blob/447225f280728e6e1a961ac21843dcf65d878441/src/gpu/ganesh/ClipStack.cpp#L246-L267)
can test a device-space rounded rectangle analytically in a fragment processor.
Its alternatives include stencil when the target and antialiasing permit it,
an atlas entry, or an uploaded software mask. These are Ganesh choices, not a
requirement to allocate a mask on every push.

### WebRender: discard unnecessary clips per primitive

WebRender builds a [clip tree](https://github.com/mozilla-firefox/firefox/blob/9916acd6c27344b937bb7311902f6718f640a97d/gfx/wr/webrender/src/clip.rs#L224-L241)
with the scene. During frame building it [checks each candidate against the primitive](https://github.com/mozilla-firefox/firefox/blob/9916acd6c27344b937bb7311902f6718f640a97d/gfx/wr/webrender/src/clip.rs#L1926-L2006).
An accepted clip drops out; a rejection drops the primitive. For partial overlap,
a normal rectangle in the same coordinate system can stay in the local vertex
clip. A partial rounded rectangle sets `needs_mask`. Thus a label wholly inside
the card need not pay for its corners.

The [GPU mask shader](https://github.com/mozilla-firefox/firefox/blob/9916acd6c27344b937bb7311902f6718f640a97d/gfx/wr/webrender/res/ps_quad_mask.glsl#L227-L270)
turns distance into antialiased coverage and selects that alpha or its inverse.
[SWGL](https://github.com/mozilla-firefox/firefox/blob/9916acd6c27344b937bb7311902f6718f640a97d/gfx/wr/swgl/README.md#L1-L9),
the software rasterizer, has an [eight-bit mask span path](https://github.com/mozilla-firefox/firefox/blob/9916acd6c27344b937bb7311902f6718f640a97d/gfx/wr/webrender/res/ps_quad_mask.glsl#L272-L296).
It can [write an opaque run at once between edge calculations](https://github.com/mozilla-firefox/firefox/blob/9916acd6c27344b937bb7311902f6718f640a97d/gfx/wr/webrender/res/ps_quad_mask.glsl#L436-L469)
and fall back to fragment shading for unsupported shapes.

### Vello: distinguish clipping each draw from clipping a group

[`vello_cpu::push_clip`](https://github.com/linebender/vello/blob/b14c41d4efb5aa1127c8509366185559cbd08720/vello_cpu/src/render.rs#L443-L481)
intersects eligible axis-aligned rectangles exactly. For a rounded outline
supplied as a path, the [strip generator receives the previous clip](https://github.com/linebender/vello/blob/b14c41d4efb5aa1127c8509366185559cbd08720/vello_common/src/clip.rs#L83-L150).
Where a solid run meets an edge it copies coverage; where two edges meet it
[multiplies their normalized alpha values](https://github.com/linebender/vello/blob/b14c41d4efb5aa1127c8509366185559cbd08720/vello_common/src/clip.rs#L495-L543).
For example, repeating a half-covered path edge gives approximately
`0.5 × 0.5 = 0.25`, unlike intersecting a shape with itself geometrically.

The separate [research GPU fine shader](https://github.com/linebender/vello/blob/b14c41d4efb5aa1127c8509366185559cbd08720/research/vello_shaders/shader/fine.wgsl#L1132-L1179)
shows a group operation. Begin-clip saves the backdrop and clears the working
colour. Deeper stacks spill to scratch. End-clip scales the accumulated
foreground by coverage and layer alpha before blending it with the backdrop.
This is not the CPU strip algorithm. The distinction matters even for one clip:
over transparent black, two opaque children each drawn at half coverage give
[source-over alpha](https://www.w3.org/TR/compositing-1/)
`0.5 + (1 − 0.5) × 0.5 = 0.75`; clipping the opaque group
once gives `0.5`.

## Metal and a matching software path

Metal's [scissor](https://developer.apple.com/documentation/metal/mtlrendercommandencoder/setscissorrect(_:))
rejects fragments outside a rectangle. It cannot reject a point inside that
rectangle but outside a rounded corner. A [stencil descriptor](https://developer.apple.com/documentation/metal/mtlstencildescriptor)
configures tests and [operations on stored stencil values](https://developer.apple.com/documentation/metal/mtlstenciloperation).
Those are GPU facilities; the CPU counterpart here is Inuit software, not a
Metal CPU backend (`docs/design/architecture.md:48–55,89–92`).

**Proposal.** Keep the rectangular intersection as a coarse bound. For a short
chain, test each surviving ancestor's original box and radius at the same sample
positions on both backends. Count a sample only if it passes **all** clips.
This preserves coincident edges. Do not attach the last radius to the
intersection box: slicing the left half off a rounded card creates a straight
cut, not two new rounded corners. For overlapping opaque children at an edge,
composite per sample before resolving, or clip a temporary group once. A mask
applied separately to each draw does not solve the `0.75` example above.

**Alternative to measure.** For deep, reused chains, generate a bounded tile of
coverage once and read it on both paths. A Metal stencil depth counter could
instead increment inside the shape where the counter equals the parent depth,
then decrement at the child depth on exit. That would need balanced draws,
a depth limit and an explicit edge sampling rule.
Prefer the shared geometric test until profiling justifies another path.

## Inuit takeaways and milestones

Proposed work against [the existing milestones](../design/architecture.md#the-milestones)
(`docs/design/architecture.md:178–205`):

- **1–2, headless and Metal:** add a high-contrast fixture with offset rounded
  parents, a photo, text, overlapping fills and an unclipped sibling. Compare
  corner, interior and straight-cut pixels. A disjoint subtree must neither
  draw nor receive a tap. Distinguish empty from unrestricted first.
- **3–5, Vulkan, phones and Space:** share parent indices and geometry, not
  backend handles. Allocate clip nodes and any tile scratch from caller memory;
  report `Full { needed }` rather than dropping ancestors
  (`docs/design/architecture.md:50–61`).
- **6–7, scrolling and reuse:** move content under a fixed rounded viewport.
  Test hits against the same ancestor shapes. Cache only after measuring reuse;
  invalidate when any ancestor's geometry or relative offset changes.
