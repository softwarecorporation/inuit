# Masonry: the widget tree and layout crate of Xilem

Masonry is a retained widget tree with a pass system, a measure-and-place layout protocol, Parley text and an
AccessKit tree, written by the Xilem project at Linebender. A widget does not draw to a screen. It records drawing
commands into a scene format that knows nothing about backends. A separate `imaging` crate then runs that scene on a
GPU through Vello and wgpu, or on a CPU rasteriser. Xilem is the reactive view layer that rebuilds the Masonry tree.
This study read the source at one commit and the published crates on crates.io.

## Facts

| Item | Value | Source |
| --- | --- | --- |
| Repository | `linebender/xilem`. Masonry is four crates in one workspace: `masonry_core`, `masonry_testing`, `masonry` and `masonry_winit`. `tree_arena` is a fifth crate used only by Masonry. Xilem's `xilem_core` and `xilem_masonry` sit beside them. | [ARCHITECTURE.md L10-L14](https://github.com/linebender/xilem/blob/1d3c28180377af3482bfabdd34382b91c20b40da/ARCHITECTURE.md#L10-L14) |
| Revision read | `1d3c28180377af3482bfabdd34382b91c20b40da`, committed 2026-12-15T12:36:09Z. Its message is "Update Masonry to Imaging 0.0.3 and its Vello adapters to 0.0.4 (#1902)". | [Commit 1d3c281](https://github.com/linebender/xilem/commit/1d3c28180377af3482bfabdd34382b91c20b40da) |
| License | `license = "Apache-2.0"` in the workspace manifest. The `LICENSE` file in each Masonry crate is the Apache License 2.0. | [Cargo.toml L40](https://github.com/linebender/xilem/blob/1d3c28180377af3482bfabdd34382b91c20b40da/Cargo.toml#L40), [masonry/LICENSE](https://github.com/linebender/xilem/blob/1d3c28180377af3482bfabdd34382b91c20b40da/masonry/LICENSE) |
| Latest version | `masonry` 0.5.0 on crates.io, published 2026-12-03. The workspace manifest is also 0.5.0. The published `masonry_core` 0.5.0 depends on `imaging` 0.0.2. The revision read uses `imaging` 0.0.3 and adapters 0.0.4. | [crates.io masonry](https://crates.io/api/v1/crates/masonry), [Cargo.toml L35](https://github.com/linebender/xilem/blob/1d3c28180377af3482bfabdd34382b91c20b40da/Cargo.toml#L35), [Cargo.toml L56-L59](https://github.com/linebender/xilem/blob/1d3c28180377af3482bfabdd34382b91c20b40da/Cargo.toml#L56-L59), [published dependencies](https://crates.io/api/v1/crates/masonry_core/0.5.0/dependencies) |
| Rust version required | `rust-version = "1.100"`, edition 2024. CI sets `RUST_MIN_VER` to 1.100. The README says "verified to compile with Rust 1.96 and later". The README and the manifest disagree. | [Cargo.toml L37-L39](https://github.com/linebender/xilem/blob/1d3c28180377af3482bfabdd34382b91c20b40da/Cargo.toml#L37-L39), [ci.yml L11](https://github.com/linebender/xilem/blob/1d3c28180377af3482bfabdd34382b91c20b40da/.github/workflows/ci.yml#L11), [masonry/README.md L207](https://github.com/linebender/xilem/blob/1d3c28180377af3482bfabdd34382b91c20b40da/masonry/README.md#L207) |
| Size | `masonry_core/src` has 14,275 lines of Rust. `masonry` has 33,748 lines: 25,572 of widget and property code, 3,411 of unit tests and 4,765 of examples. `masonry_testing` has 2,758, `masonry_winit` 2,062 and `tree_arena` 1,893. The shallow sparse clone is 7.1 MB on disk. | Measured with `wc -l` and `git ls-files` in the clone |
| Reference pictures | 222 PNG files in `masonry/screenshots`. 210 calls to `assert_render_snapshot!` under `masonry/src`. | Measured with `git ls-files` and `rg` in the clone |
| Unsafe code | The workspace lints deny `unsafe_code`, except where the Android target needs one attribute. | [Cargo.toml L96-L101](https://github.com/linebender/xilem/blob/1d3c28180377af3482bfabdd34382b91c20b40da/Cargo.toml#L96-L101) |

## Drawing

Widgets receive an `imaging::Painter` and record commands. The `Widget` trait has three paint methods: `pre_paint` for
shadow, background and border, `paint` for content, and `post_paint` for what goes on top of the children
([widget.rs L378-L414](https://github.com/linebender/xilem/blob/1d3c28180377af3482bfabdd34382b91c20b40da/masonry_core/src/core/widget.rs#L378-L414)).
The default `pre_paint` fills the background, strokes the border and paints the box shadow from properties
([widget_paint.rs L47-L119](https://github.com/linebender/xilem/blob/1d3c28180377af3482bfabdd34382b91c20b40da/masonry_core/src/core/widget_paint.rs#L47-L119)).

The paint pass records each widget into one of three scenes held in a cache by `WidgetId`. It re-records only a widget
whose paint flag is set. It then appends the scenes, with the widget's transform, into one scene per layer, and wraps a
widget's clipped children in a clip command
([paint.rs L68-L121](https://github.com/linebender/xilem/blob/1d3c28180377af3482bfabdd34382b91c20b40da/masonry_core/src/passes/paint.rs#L68-L121)).
The result of `RenderRoot::redraw` is a `VisualLayerPlan`: a list of layers in painter order, each with a transform, and
either a scene or an `External` placeholder for content the host draws
([visual_layers.rs L14-L90](https://github.com/linebender/xilem/blob/1d3c28180377af3482bfabdd34382b91c20b40da/masonry_core/src/app/visual_layers.rs#L14-L90)).

The scene format comes from the `imaging` crate. Its documentation describes it as "Draw and render 2D graphics across
CPU and GPU backends", with a streaming `Painter`, a `PaintSink` trait and an owned `record::Scene` that can be validated
and replayed ([docs.rs imaging 0.0.3](https://docs.rs/imaging/0.0.3/imaging/), read 2026-12-21).

The GPU path lives in `masonry_winit`. Its default feature creates an `imaging_vello::VelloRenderer`, described as a
renderer that "executes `imaging` commands into caller-owned texture views using `vello` + `wgpu`"
([event_loop_runner.rs L127-L146](https://github.com/linebender/xilem/blob/1d3c28180377af3482bfabdd34382b91c20b40da/masonry_winit/src/event_loop_runner.rs#L127-L146),
[docs.rs VelloRenderer](https://docs.rs/imaging_vello/0.0.4/imaging_vello/struct.VelloRenderer.html), read 2026-12-21).
The crate depends on `vello` 0.12.1 and `wgpu` 30.0.2
([crates.io dependencies](https://crates.io/api/v1/crates/imaging_vello/0.0.4/dependencies), read 2026-12-21).
Any type implementing `imaging_wgpu::TextureRenderer` can replace it. One frame goes through these steps:

1. `redraw()` returns the layer plan and, if accessibility is on, a tree update.
2. The host fills the window with the base colour, then replays the root scene scaled by the window's scale factor, then
   each overlay layer, into one new scene.
3. The renderer draws that scene into a texture view.
4. A blit copies the texture to the swap chain. The host submits, presents, and then blocks until the GPU has finished
   ([event_loop_runner.rs L608-L760](https://github.com/linebender/xilem/blob/1d3c28180377af3482bfabdd34382b91c20b40da/masonry_winit/src/event_loop_runner.rs#L608-L760)).

The intermediate texture is `Rgba8Unorm` with storage, sampling, copy and render-attachment uses, so that one texture
serves both Vello's compute path and its hybrid path
([vello_util.rs L313-L339](https://github.com/linebender/xilem/blob/1d3c28180377af3482bfabdd34382b91c20b40da/masonry_winit/src/vello_util.rs#L313-L339)).
The host requests the `CLEAR_TEXTURE` feature and default limits
([vello_util.rs L279-L285](https://github.com/linebender/xilem/blob/1d3c28180377af3482bfabdd34382b91c20b40da/masonry_winit/src/vello_util.rs#L279-L285)).

The CPU path is `imaging_vello_cpu::VelloCpuRenderer`, described as a renderer that "executes `imaging` commands using
`vello_cpu`". It writes an RGBA8 image and runs in Vello CPU's `OptimizeSpeed` mode by default
([docs.rs VelloCpuRenderer](https://docs.rs/imaging_vello_cpu/0.0.4/imaging_vello_cpu/struct.VelloCpuRenderer.html), read 2026-12-21).
It depends on `vello_cpu` 0.5.0, `vello_common` 0.5.0 and `glifo` 0.6.0
([crates.io dependencies](https://crates.io/api/v1/crates/imaging_vello_cpu/0.0.4/dependencies), read 2026-12-21).
Only the test harness uses it. The window backend has no CPU fallback.

Masonry does not track damage regions. The paint pass carries a "TODO - Handle damage regions" comment
([paint.rs L45-L46](https://github.com/linebender/xilem/blob/1d3c28180377af3482bfabdd34382b91c20b40da/masonry_core/src/passes/paint.rs#L45-L46)).
Every redraw builds a new full-window scene and renders it whole. What is saved is the recording step for widgets that
did not change.

Two documents lag the code. The pass guide says the paint pass "gets a Vello Scene description"
([pass_system.md L230-L231](https://github.com/linebender/xilem/blob/1d3c28180377af3482bfabdd34382b91c20b40da/masonry_core/src/doc/pass_system.md#L230-L231)) and the architecture diagram draws an
edge from `masonry_core` to Vello ([ARCHITECTURE.md L88](https://github.com/linebender/xilem/blob/1d3c28180377af3482bfabdd34382b91c20b40da/ARCHITECTURE.md#L88)).
The manifest depends on `imaging` instead
([masonry_core/Cargo.toml L30](https://github.com/linebender/xilem/blob/1d3c28180377af3482bfabdd34382b91c20b40da/masonry_core/Cargo.toml#L30)).

The SVG widget does not record vector commands. It rasterises the SVG with resvg and tiny-skia into a pixmap, then draws
the pixmap as an image
([svg.rs L173-L221](https://github.com/linebender/xilem/blob/1d3c28180377af3482bfabdd34382b91c20b40da/masonry/src/widgets/svg.rs#L173-L221)).

## Text and layout

Text is laid out by Parley 0.12.0. The font system is Fontique, reached through Parley. `RenderRoot` owns one
`FontContext` with a font collection and a source cache, and one `LayoutContext<BrushIndex>` for all widgets
([render_root.rs L141-L146](https://github.com/linebender/xilem/blob/1d3c28180377af3482bfabdd34382b91c20b40da/masonry_core/src/app/render_root.rs#L141-L146)).
The collection loads system fonts only if the host asks for them
([render_root.rs L239-L241](https://github.com/linebender/xilem/blob/1d3c28180377af3482bfabdd34382b91c20b40da/masonry_core/src/app/render_root.rs#L239-L241)).
`RenderRoot::register_fonts` adds font data and runs a pass that tells widgets the font set changed
([render_root.rs L687-L695](https://github.com/linebender/xilem/blob/1d3c28180377af3482bfabdd34382b91c20b40da/masonry_core/src/app/render_root.rs#L687-L695)).
A colour in a text style is a `BrushIndex`, an index into a list of brushes passed at paint time. The comment says this
lets brush details change without a relayout
([text.rs L19-L32](https://github.com/linebender/xilem/blob/1d3c28180377af3482bfabdd34382b91c20b40da/masonry_core/src/core/text.rs#L19-L32)).

The `Label` widget shows the full text pipeline:

- It builds a layout with Parley's ranged builder, pushes its styles as defaults, calls `build_into`, then calls
  `break_all_lines` with a maximum advance
  ([label.rs L436-L442](https://github.com/linebender/xilem/blob/1d3c28180377af3482bfabdd34382b91c20b40da/masonry/src/widgets/label.rs#L436-L442)).
- The `LineBreaking` property picks the advance. `WordWrap` uses the space the parent offers. `Clip` and `Overflow`
  pass no limit ([label.rs L532-L561](https://github.com/linebender/xilem/blob/1d3c28180377af3482bfabdd34382b91c20b40da/masonry/src/widgets/label.rs#L532-L561)).
- It keeps up to five finished layouts, keyed by the advance they were built with, and reuses one that still fits
  ([label.rs L375](https://github.com/linebender/xilem/blob/1d3c28180377af3482bfabdd34382b91c20b40da/masonry/src/widgets/label.rs#L375),
  [label.rs L397-L432](https://github.com/linebender/xilem/blob/1d3c28180377af3482bfabdd34382b91c20b40da/masonry/src/widgets/label.rs#L397-L432)).
- It lays out at scale 1.0, and a comment asks whether a different scale should be used
  ([label.rs L434-L436](https://github.com/linebender/xilem/blob/1d3c28180377af3482bfabdd34382b91c20b40da/masonry/src/widgets/label.rs#L434-L436)).
  The window backend scales the whole scene by the scale factor when it replays it.

Painting text does not rasterise glyphs. `render_text` walks lines and glyph runs, strokes underlines and strikethroughs,
and emits each run as a glyph command with the font, the brush, the size, variable-font coordinates and a hinting flag. The backend
rasterises the glyphs
([text.rs L45-L147](https://github.com/linebender/xilem/blob/1d3c28180377af3482bfabdd34382b91c20b40da/masonry_core/src/core/text.rs#L45-L147)).
The only use of Skrifa in the two Masonry crates that I found reads font names for the accessibility tree
([text_accessibility.rs L17-L19](https://github.com/linebender/xilem/blob/1d3c28180377af3482bfabdd34382b91c20b40da/masonry_core/src/core/text_accessibility.rs#L17-L19)).

Layout does not use Taffy. A search for "taffy" in the six crates at this revision found nothing. Layout is a protocol
between a parent and its children:

- A widget answers `measure` with one `Length` for one axis. The request is `MinContent`, `MaxContent` or
  `FitContent(space)`, with an optional length for the other axis
  ([widget.rs L321-L328](https://github.com/linebender/xilem/blob/1d3c28180377af3482bfabdd34382b91c20b40da/masonry_core/src/core/widget.rs#L321-L328),
  [len_req.rs L9-L17](https://github.com/linebender/xilem/blob/1d3c28180377af3482bfabdd34382b91c20b40da/masonry_core/src/layout/len_req.rs#L9-L17)).
- Masonry reads the widget's `Dimensions` property first and measures only when the dimension is not fixed. It adds
  border and padding to the content length before returning a border-box length
  ([layout.rs L27-L56](https://github.com/linebender/xilem/blob/1d3c28180377af3482bfabdd34382b91c20b40da/masonry_core/src/passes/layout.rs#L27-L56),
  [layout.rs L127-L184](https://github.com/linebender/xilem/blob/1d3c28180377af3482bfabdd34382b91c20b40da/masonry_core/src/passes/layout.rs#L127-L184)).
- Measurements are cached by axis, request and cross length. In debug builds Masonry measures again and panics if the
  answer differs, which checks that `measure` is a pure function of its inputs
  ([layout.rs L63-L114](https://github.com/linebender/xilem/blob/1d3c28180377af3482bfabdd34382b91c20b40da/masonry_core/src/passes/layout.rs#L63-L114)).
- In `layout`, a container must compute each child's size, call `run_layout` with the size it chooses, and call
  `place_child` with an origin. Skipping a child is an error. A child whose chosen size has not changed is not laid out
  again ([widget.rs L330-L366](https://github.com/linebender/xilem/blob/1d3c28180377af3482bfabdd34382b91c20b40da/masonry_core/src/core/widget.rs#L330-L366),
  [layout.rs L357-L361](https://github.com/linebender/xilem/blob/1d3c28180377af3482bfabdd34382b91c20b40da/masonry_core/src/passes/layout.rs#L357-L361)).
- `place_child` rounds the origin and the end point to whole pixels. A comment says display scale is not yet taken into
  account ([layout.rs L519-L536](https://github.com/linebender/xilem/blob/1d3c28180377af3482bfabdd34382b91c20b40da/masonry_core/src/passes/layout.rs#L519-L536)).

A separate `compose` pass runs after layout. It multiplies each widget's local transform into a window transform from the
root down, so that a scroll changes transforms without a layout pass
([compose.rs L13-L75](https://github.com/linebender/xilem/blob/1d3c28180377af3482bfabdd34382b91c20b40da/masonry_core/src/passes/compose.rs#L13-L75)).
The built-in `Flex` widget gives each child a flex factor and a basis, then distributes free space in one step. Its
documentation says there is "no fine-grained support for flex grow or flex shrink"
([flex.rs L21-L44](https://github.com/linebender/xilem/blob/1d3c28180377af3482bfabdd34382b91c20b40da/masonry/src/widgets/flex.rs#L21-L44)).

Styling is a small cascade. A widget carries a set of class names and status flags. A `PropertyStack` is a list of layers,
each a `Selector` and a property set. A `Selector` matches a subset of the widget's classes and any of four status flags:
hovered, active, disabled and focused. Lookup walks the layers from the top and returns the first match
([property_stack.rs L15-L23](https://github.com/linebender/xilem/blob/1d3c28180377af3482bfabdd34382b91c20b40da/masonry_core/src/core/property_stack.rs#L15-L23),
[property_stack.rs L107-L141](https://github.com/linebender/xilem/blob/1d3c28180377af3482bfabdd34382b91c20b40da/masonry_core/src/core/property_stack.rs#L107-L141),
[selector.rs L11-L69](https://github.com/linebender/xilem/blob/1d3c28180377af3482bfabdd34382b91c20b40da/masonry_core/src/core/selector.rs#L11-L69)).
The selector type I read has no combinators. Local properties on the widget win over the stack, and per-type defaults come
last ([masonry_concepts.md L188-L196](https://github.com/linebender/xilem/blob/1d3c28180377af3482bfabdd34382b91c20b40da/masonry_core/src/doc/masonry_concepts.md#L188-L196)).

Masonry lays out for a horizontal top-to-bottom writing mode only, and its concepts document says it has "no special-case behavior
for RTL and vertical writing modes"
([masonry_concepts.md L293-L300](https://github.com/linebender/xilem/blob/1d3c28180377af3482bfabdd34382b91c20b40da/masonry_core/src/doc/masonry_concepts.md#L293-L300)).

## Element tree

`RenderRoot` owns the tree. It holds a `WidgetArena`, a property arena and the shared state for all passes
([render_root.rs L63-L75](https://github.com/linebender/xilem/blob/1d3c28180377af3482bfabdd34382b91c20b40da/masonry_core/src/app/render_root.rs#L63-L75)).
Each arena node holds a boxed trait object, a `WidgetState`, a local property set and a class set
([widget_arena.rs L12-L17](https://github.com/linebender/xilem/blob/1d3c28180377af3482bfabdd34382b91c20b40da/masonry_core/src/core/widget_arena.rs#L12-L17)).
The arena comes from the `tree_arena` crate. Its default tree stores each node's children in a vector inside the node and
keeps a parent map, so finding a child costs time in the number of children and reaching a node costs time in its depth
([tree_arena/src/lib.rs L29-L34](https://github.com/linebender/xilem/blob/1d3c28180377af3482bfabdd34382b91c20b40da/tree_arena/src/lib.rs#L29-L34)).

A container names its children by returning their ids from `children_ids`, and registers each one in `register_children`
([widget.rs L233-L240](https://github.com/linebender/xilem/blob/1d3c28180377af3482bfabdd34382b91c20b40da/masonry_core/src/core/widget.rs#L233-L240),
[widget.rs L447](https://github.com/linebender/xilem/blob/1d3c28180377af3482bfabdd34382b91c20b40da/masonry_core/src/core/widget.rs#L447)).
A widget is built as a `NewWidget`, which carries the widget, an id, options, properties, classes and an optional tag
before it is inserted
([widget_pod.rs L31-L50](https://github.com/linebender/xilem/blob/1d3c28180377af3482bfabdd34382b91c20b40da/masonry_core/src/core/widget_pod.rs#L31-L50)).
A `WidgetTag<W>` is a typed handle for finding one widget later
([widget_tag.rs L10-L25](https://github.com/linebender/xilem/blob/1d3c28180377af3482bfabdd34382b91c20b40da/masonry_core/src/core/widget_tag.rs#L10-L25)).

Every widget state carries invalidation flags with a fixed naming scheme: `request_xxx` means this widget asked for a
pass, and `needs_xxx` means this widget or a descendant did. Flags are merged upward after each visit
([widget_state.rs L31-L37](https://github.com/linebender/xilem/blob/1d3c28180377af3482bfabdd34382b91c20b40da/masonry_core/src/core/widget_state.rs#L31-L37)).
The document warns that a flag a pass fails to clear makes the tree request that pass on every frame
([widget_state.rs L48-L67](https://github.com/linebender/xilem/blob/1d3c28180377af3482bfabdd34382b91c20b40da/masonry_core/src/core/widget_state.rs#L48-L67)).

Updates run as passes. After an event, Masonry runs twelve rewrite passes in a fixed order: mutate, action, tree update,
disabled, stashed, focusable, focus, layout, scroll, compose, pointer and properties. It repeats the whole sequence at most
four times if a pass requests an earlier one
([render_root.rs L966-L999](https://github.com/linebender/xilem/blob/1d3c28180377af3482bfabdd34382b91c20b40da/masonry_core/src/app/render_root.rs#L966-L999)).
Code outside the tree changes it through `WidgetMut`, obtained from `RenderRoot::edit_widget` or queued with
`mutate_later`. The tree update pass then registers new children and tells them they were added
([pass_system.md L103-L138](https://github.com/linebender/xilem/blob/1d3c28180377af3482bfabdd34382b91c20b40da/masonry_core/src/doc/pass_system.md#L103-L138)).
A widget can be stashed. A stashed widget keeps its state but gets no events, is not painted and leaves the accessibility
tree ([masonry_concepts.md L131-L139](https://github.com/linebender/xilem/blob/1d3c28180377af3482bfabdd34382b91c20b40da/masonry_core/src/doc/masonry_concepts.md#L131-L139)).

Masonry does no diffing of its own. Its architecture file states that it "has no reconciliation logic"
([masonry/ARCHITECTURE.md L13-L16](https://github.com/linebender/xilem/blob/1d3c28180377af3482bfabdd34382b91c20b40da/masonry/ARCHITECTURE.md#L13-L16)).
That work is in Xilem:

- A `View` is a short-lived value with `build`, `rebuild`, `teardown` and `message` methods. `rebuild` receives the previous
  view and a mutable handle to the existing element
  ([view.rs L53-L102](https://github.com/linebender/xilem/blob/1d3c28180377af3482bfabdd34382b91c20b40da/xilem_core/src/view.rs#L53-L102)).
- Each view pushes a `ViewId` onto a path while it builds. The path routes a message back to the view that sent it
  ([view_ctx.rs L6-L70](https://github.com/linebender/xilem/blob/1d3c28180377af3482bfabdd34382b91c20b40da/xilem_core/src/view_ctx.rs#L6-L70)).
- A `Vec` of views rebuilds the items common to both lists in place, tears down the removed tail and builds the new tail.
  Its `ViewId` packs the index in the low 32 bits and a generation in the high 32 bits. A message whose generation no
  longer matches is dropped as stale
  ([impl_vec.rs L36-L57](https://github.com/linebender/xilem/blob/1d3c28180377af3482bfabdd34382b91c20b40da/xilem_core/src/view_sequences/impl_vec.rs#L36-L57),
  [impl_vec.rs L106-L189](https://github.com/linebender/xilem/blob/1d3c28180377af3482bfabdd34382b91c20b40da/xilem_core/src/view_sequences/impl_vec.rs#L106-L189),
  [impl_vec.rs L210-L231](https://github.com/linebender/xilem/blob/1d3c28180377af3482bfabdd34382b91c20b40da/xilem_core/src/view_sequences/impl_vec.rs#L210-L231)).
- The Masonry adapter maps each widget that emits an action to its view path
  ([xilem_masonry/src/view_ctx.rs L14-L25](https://github.com/linebender/xilem/blob/1d3c28180377af3482bfabdd34382b91c20b40da/xilem_masonry/src/view_ctx.rs#L14-L25),
  [view_ctx.rs L69-L73](https://github.com/linebender/xilem/blob/1d3c28180377af3482bfabdd34382b91c20b40da/xilem_masonry/src/view_ctx.rs#L69-L73)).
  A rebuild gets a `WidgetMut` to the root and works from there
  ([masonry_root.rs L45-L71](https://github.com/linebender/xilem/blob/1d3c28180377af3482bfabdd34382b91c20b40da/xilem_masonry/src/masonry_root.rs#L45-L71)).
- A view changes the widget only where its own data changed. `Button::rebuild` sets the disabled flag only if it differs,
  then rebuilds its child view
  ([view/button.rs L190-L211](https://github.com/linebender/xilem/blob/1d3c28180377af3482bfabdd34382b91c20b40da/xilem_masonry/src/view/button.rs#L190-L211)).

## Input

Pointer, text and accessibility events come from the `ui-events` crate, which Masonry reuses for interoperability with other
toolkits ([lib.rs L21](https://github.com/linebender/xilem/blob/1d3c28180377af3482bfabdd34382b91c20b40da/masonry_core/src/lib.rs#L21)).
Each event goes to one target widget and then to each parent until a widget marks it handled
([event.rs L73-L146](https://github.com/linebender/xilem/blob/1d3c28180377af3482bfabdd34382b91c20b40da/masonry_core/src/passes/event.rs#L73-L146)).

For a pointer event the target is the widget that captured the pointer, or else the widget under the pointer. Hit testing
starts at the root and returns early when the point is outside a widget's bounding box, when the widget is stashed or when
the point is outside its clip path. It tests children from last to first
([event.rs L19-L40](https://github.com/linebender/xilem/blob/1d3c28180377af3482bfabdd34382b91c20b40da/masonry_core/src/passes/event.rs#L19-L40),
[widget.rs L597-L623](https://github.com/linebender/xilem/blob/1d3c28180377af3482bfabdd34382b91c20b40da/masonry_core/src/core/widget.rs#L597-L623)).
A widget may capture the pointer only on a button-down event, and Masonry releases the capture on button-up or cancel
([event.rs L265-L283](https://github.com/linebender/xilem/blob/1d3c28180377af3482bfabdd34382b91c20b40da/masonry_core/src/passes/event.rs#L265-L283)).
A text event goes to the focused widget, or to the focus fallback when nothing is focused
([event.rs L318-L326](https://github.com/linebender/xilem/blob/1d3c28180377af3482bfabdd34382b91c20b40da/masonry_core/src/passes/event.rs#L318-L326)).
Masonry handles Tab itself when no widget did. It walks the tree in order, or in reverse order, from the focus anchor and
focuses the first widget that accepts focus
([event.rs L341-L351](https://github.com/linebender/xilem/blob/1d3c28180377af3482bfabdd34382b91c20b40da/masonry_core/src/passes/event.rs#L341-L351),
[update.rs L537-L579](https://github.com/linebender/xilem/blob/1d3c28180377af3482bfabdd34382b91c20b40da/masonry_core/src/passes/update.rs#L537-L579)).

Accessibility is built from the same widgets. A widget returns a role and fills an AccessKit node
([widget.rs L416-L433](https://github.com/linebender/xilem/blob/1d3c28180377af3482bfabdd34382b91c20b40da/masonry_core/src/core/widget.rs#L416-L433)).
The pass sets each node's id from its `WidgetId`, its bounds, transform and children from the widget state, and adds Focus
and Blur actions where they apply. It wraps everything in a `Role::Window` node
([accessibility.rs L86-L188](https://github.com/linebender/xilem/blob/1d3c28180377af3482bfabdd34382b91c20b40da/masonry_core/src/passes/accessibility.rs#L86-L188)).
The tree is built only after the host enables it
([render_root.rs L605-L617](https://github.com/linebender/xilem/blob/1d3c28180377af3482bfabdd34382b91c20b40da/masonry_core/src/app/render_root.rs#L605-L617)).
An action from the platform is turned back into a `WidgetId` and dispatched to that widget
([render_root.rs L652-L672](https://github.com/linebender/xilem/blob/1d3c28180377af3482bfabdd34382b91c20b40da/masonry_core/src/app/render_root.rs#L652-L672)).
The window backend hands the update to `accesskit_winit` after each redraw
([event_loop_runner.rs L653-L655](https://github.com/linebender/xilem/blob/1d3c28180377af3482bfabdd34382b91c20b40da/masonry_winit/src/event_loop_runner.rs#L653-L655)).

The tree talks to its host through signals: redraw, animation frame, cursor, IME, clipboard, window drag and exit, among
others ([render_root.rs L266-L334](https://github.com/linebender/xilem/blob/1d3c28180377af3482bfabdd34382b91c20b40da/masonry_core/src/app/render_root.rs#L266-L334)).
A redraw is requested only when something needs paint or the accessibility tree needs rebuilding, and an animation frame
only while a widget asks for one
([render_root.rs L1001-L1012](https://github.com/linebender/xilem/blob/1d3c28180377af3482bfabdd34382b91c20b40da/masonry_core/src/app/render_root.rs#L1001-L1012)).
Widgets can set timers on a clock that the host supplies
([render_root.rs L367-L372](https://github.com/linebender/xilem/blob/1d3c28180377af3482bfabdd34382b91c20b40da/masonry_core/src/app/render_root.rs#L367-L372)).

## Headless rendering

The `masonry_testing` crate provides `TestHarness`, which hosts any widget tree without a window. It can send pointer,
keyboard and accessibility events, move time forward and compare pictures
([masonry_testing/src/lib.rs L11-L28](https://github.com/linebender/xilem/blob/1d3c28180377af3482bfabdd34382b91c20b40da/masonry_testing/src/lib.rs#L11-L28)).

| Part | What it does | Source |
| --- | --- | --- |
| Clock | The harness owns an `Instant` in a shared cell and passes a closure that reads it to `RenderRoot::new_with_clock`. `advance_time` moves the clock, sends an animation frame and delivers due timers. | [harness.rs L397-L411](https://github.com/linebender/xilem/blob/1d3c28180377af3482bfabdd34382b91c20b40da/masonry_testing/src/harness.rs#L397-L411), [harness.rs L892-L898](https://github.com/linebender/xilem/blob/1d3c28180377af3482bfabdd34382b91c20b40da/masonry_testing/src/harness.rs#L892-L898) |
| Fonts | It registers a bundled Roboto file as the test font and turns system fonts off, so output is the same on every platform. | [harness.rs L382](https://github.com/linebender/xilem/blob/1d3c28180377af3482bfabdd34382b91c20b40da/masonry_testing/src/harness.rs#L382), [harness.rs L402-L408](https://github.com/linebender/xilem/blob/1d3c28180377af3482bfabdd34382b91c20b40da/masonry_testing/src/harness.rs#L402-L408) |
| Picture | `render` calls `redraw`, fills the background, replays every layer with padding and scale into one scene, and rasterises it with `VelloCpuRenderer` into an RGBA8 image. No GPU is involved. | [harness.rs L555-L589](https://github.com/linebender/xilem/blob/1d3c28180377af3482bfabdd34382b91c20b40da/masonry_testing/src/harness.rs#L555-L589) |
| Accessibility tree | `redraw` also applies the tree update to an `accesskit_consumer::Tree` that a test can read. | [harness.rs L599-L611](https://github.com/linebender/xilem/blob/1d3c28180377af3482bfabdd34382b91c20b40da/masonry_testing/src/harness.rs#L599-L611) |
| Input helpers | The harness has methods for mouse movement, clicks on a tagged widget, wheel scrolling, typing, Tab, focus and accessibility clicks. | [harness.rs L629-L881](https://github.com/linebender/xilem/blob/1d3c28180377af3482bfabdd34382b91c20b40da/masonry_testing/src/harness.rs#L629-L881) |
| Snapshot | `assert_render_snapshot!` compares the picture with `screenshots/<name>.png` next to the crate's manifest. A mismatch writes a `.new.png` and a `.diff.png` file. Setting `MASONRY_TEST_BLESS` overwrites the reference. Each saved PNG is optimised with oxipng and must stay under a size limit of 8 KiB by default. | [harness.rs L203-L233](https://github.com/linebender/xilem/blob/1d3c28180377af3482bfabdd34382b91c20b40da/masonry_testing/src/harness.rs#L203-L233), [harness.rs L1175-L1277](https://github.com/linebender/xilem/blob/1d3c28180377af3482bfabdd34382b91c20b40da/masonry_testing/src/harness.rs#L1175-L1277) |
| Comparison | Two pictures match only if every pixel has the same value in every channel. | [screenshots.rs L22-L63](https://github.com/linebender/xilem/blob/1d3c28180377af3482bfabdd34382b91c20b40da/masonry_testing/src/screenshots.rs#L22-L63) |
| Method recording | A `Recorder` wrapper logs every method Masonry calls on a widget. | [lib.rs L76-L84](https://github.com/linebender/xilem/blob/1d3c28180377af3482bfabdd34382b91c20b40da/masonry_testing/src/lib.rs#L76-L84) |

The harness is a Rust API. I found no command-line flags for a picture, a tree dump or scripted input in these crates.

## Phones, embedded devices and no_std

Masonry reaches platforms through winit. Its README names two window backends: `masonry_winit` for most platforms and
`masonry_android_view` for Android, which it calls "not yet generally usable"
([masonry/README.md L60-L64](https://github.com/linebender/xilem/blob/1d3c28180377af3482bfabdd34382b91c20b40da/masonry/README.md#L60-L64)).
CI checks desktop builds on Windows, macOS and Linux
([ci.yml L151-L154](https://github.com/linebender/xilem/blob/1d3c28180377af3482bfabdd34382b91c20b40da/.github/workflows/ci.yml#L151-L154))
and runs `cargo apk check` for `aarch64-linux-android` on five Xilem examples
([ci.yml L353-L375](https://github.com/linebender/xilem/blob/1d3c28180377af3482bfabdd34382b91c20b40da/.github/workflows/ci.yml#L353-L375)).

For the web, CI excludes every Masonry crate from its wasm32 jobs under the comment "List of packages that can not target
Wasm" ([ci.yml L12-L20](https://github.com/linebender/xilem/blob/1d3c28180377af3482bfabdd34382b91c20b40da/.github/workflows/ci.yml#L12-L20)).
`masonry_core` still has wasm32 dependencies, such as `web-time`, and swaps `std::time` for `web_time` on that target
([masonry_core/Cargo.toml L47-L50](https://github.com/linebender/xilem/blob/1d3c28180377af3482bfabdd34382b91c20b40da/masonry_core/Cargo.toml#L47-L50),
[util.rs L123-L127](https://github.com/linebender/xilem/blob/1d3c28180377af3482bfabdd34382b91c20b40da/masonry_core/src/util.rs#L123-L127)).
Xilem's web framework, `xilem_web`, is built on the DOM and does not use Masonry
([ARCHITECTURE.md L9](https://github.com/linebender/xilem/blob/1d3c28180377af3482bfabdd34382b91c20b40da/ARCHITECTURE.md#L9)).

| Part | Standard library today | What the code needs from it |
| --- | --- | --- |
| `tree_arena` | Not used. The crate is `#![no_std]` with `extern crate alloc`, and depends only on `hashbrown`. | Nothing. [tree_arena/src/lib.rs L86-L92](https://github.com/linebender/xilem/blob/1d3c28180377af3482bfabdd34382b91c20b40da/tree_arena/src/lib.rs#L86-L92) |
| `imaging` command stream | Documented as `no_std` with `default-features = false` and the `libm` feature. I did not test this. | Its documentation. [docs.rs imaging 0.0.3](https://docs.rs/imaging/0.0.3/imaging/), read 2026-12-21 |
| `masonry_core` | Used. 99 references to `std::` in 31 files. | Hash maps and sets, `Arc`, atomics, environment variables for debug switches, a clock, boxed closures, and `tracing` with default features. Measured with `rg` |
| `masonry` widgets | Used. 100 references to `std::` in 58 files. SVG goes through resvg and tiny-skia. | The same, plus image decoding. Measured with `rg` |
| `masonry_testing` | Used. 43 references to `std::` in 8 files. | Files, the system clock, PNG coding. Measured with `rg` |
| `masonry_winit` | Used. 16 references to `std::` in 4 files. | winit, wgpu, the clipboard, threads. Measured with `rg` |
| Parley, Skrifa, AccessKit, Peniko, Kurbo | Used. `masonry_core` enables Skrifa's `std` feature explicitly. | Not read. [Cargo.toml L63](https://github.com/linebender/xilem/blob/1d3c28180377af3482bfabdd34382b91c20b40da/Cargo.toml#L63) |

Two parts are already shaped for a host without an operating system. The timer clock is a closure the host supplies, so a
guest could provide its own
([render_root.rs L367-L372](https://github.com/linebender/xilem/blob/1d3c28180377af3482bfabdd34382b91c20b40da/masonry_core/src/app/render_root.rs#L367-L372)).
The drawing scene holds no window or GPU types, and the CPU renderer reads the same scene as the GPU renderer. Nothing in Masonry builds
without `std` today, and nothing in it runs without an operating system.

## What Inuit should borrow

This study suggests the following for Inuit. None of it is a decision.

1. **A scene that both painters read.** Masonry records commands into a backend neutral scene, and the same scene feeds a
   wgpu renderer and a CPU rasteriser. The scene needs no window or GPU types
   ([visual_layers.rs L68-L90](https://github.com/linebender/xilem/blob/1d3c28180377af3482bfabdd34382b91c20b40da/masonry_core/src/app/visual_layers.rs#L68-L90)).
2. **Cached recording per node.** A node that did not change keeps its recorded scene, and the frame is assembled from the
   cached parts ([paint.rs L68-L121](https://github.com/linebender/xilem/blob/1d3c28180377af3482bfabdd34382b91c20b40da/masonry_core/src/passes/paint.rs#L68-L121)).
3. **Invalidation flags with a merge step.** Each node carries `request_` and `needs_` flags, and passes skip nodes whose
   flags are clear. The number of repeat rounds is bounded
   ([widget_state.rs L31-L37](https://github.com/linebender/xilem/blob/1d3c28180377af3482bfabdd34382b91c20b40da/masonry_core/src/core/widget_state.rs#L31-L37),
   [render_root.rs L966-L999](https://github.com/linebender/xilem/blob/1d3c28180377af3482bfabdd34382b91c20b40da/masonry_core/src/app/render_root.rs#L966-L999)).
4. **A measure protocol with a checked cache.** Measurements are cached by axis, request and cross length, and debug builds
   check that measurement is pure
   ([layout.rs L63-L114](https://github.com/linebender/xilem/blob/1d3c28180377af3482bfabdd34382b91c20b40da/masonry_core/src/passes/layout.rs#L63-L114)).
5. **Compose apart from layout.** Scrolling and transforms update in a cheaper pass than layout
   ([compose.rs L13-L75](https://github.com/linebender/xilem/blob/1d3c28180377af3482bfabdd34382b91c20b40da/masonry_core/src/passes/compose.rs#L13-L75)).
6. **A host-supplied clock.** Timers and animation frames run on a clock the host injects, which lets a headless run step
   time ([render_root.rs L367-L372](https://github.com/linebender/xilem/blob/1d3c28180377af3482bfabdd34382b91c20b40da/masonry_core/src/app/render_root.rs#L367-L372)).
7. **A headless harness with exact pictures.** One bundled font, no system fonts, a CPU renderer and a small budget per
   reference picture keep snapshots stable and small
   ([harness.rs L382-L411](https://github.com/linebender/xilem/blob/1d3c28180377af3482bfabdd34382b91c20b40da/masonry_testing/src/harness.rs#L382-L411),
   [harness.rs L1175-L1277](https://github.com/linebender/xilem/blob/1d3c28180377af3482bfabdd34382b91c20b40da/masonry_testing/src/harness.rs#L1175-L1277)).
8. **Accessibility from the same nodes.** Each widget supplies a role and a node, and the tree is built only when a
   platform asks for it
   ([accessibility.rs L86-L188](https://github.com/linebender/xilem/blob/1d3c28180377af3482bfabdd34382b91c20b40da/masonry_core/src/passes/accessibility.rs#L86-L188)).
9. **A layer with an external placeholder.** A layer can be a scene or a placeholder for content the host draws
   ([visual_layers.rs L78-L90](https://github.com/linebender/xilem/blob/1d3c28180377af3482bfabdd34382b91c20b40da/masonry_core/src/app/visual_layers.rs#L78-L90)).
10. **Generational ids for repeated items.** Xilem keeps list items stable by index and generation and drops stale messages
    ([impl_vec.rs L36-L57](https://github.com/linebender/xilem/blob/1d3c28180377af3482bfabdd34382b91c20b40da/xilem_core/src/view_sequences/impl_vec.rs#L36-L57)).

## What Inuit should avoid

1. **A tree of boxed trait objects.** Each node is a `Box<dyn Widget>` with hash maps for tags, properties and scenes
   ([widget_arena.rs L12-L17](https://github.com/linebender/xilem/blob/1d3c28180377af3482bfabdd34382b91c20b40da/masonry_core/src/core/widget_arena.rs#L12-L17),
   [render_root.rs L160-L171](https://github.com/linebender/xilem/blob/1d3c28180377af3482bfabdd34382b91c20b40da/masonry_core/src/app/render_root.rs#L160-L171)).
   A tree read from a JSON description could be arrays of plain records instead.
2. **Class names stored as strings.** Classes are a `HashSet<String>` and selectors compare string sets
   ([widget_pod.rs L47](https://github.com/linebender/xilem/blob/1d3c28180377af3482bfabdd34382b91c20b40da/masonry_core/src/core/widget_pod.rs#L47),
   [selector.rs L13](https://github.com/linebender/xilem/blob/1d3c28180377af3482bfabdd34382b91c20b40da/masonry_core/src/core/selector.rs#L13)).
3. **Whole-frame redraw.** Masonry has no damage regions and waits for the GPU after each present
   ([paint.rs L45-L46](https://github.com/linebender/xilem/blob/1d3c28180377af3482bfabdd34382b91c20b40da/masonry_core/src/passes/paint.rs#L45-L46),
   [event_loop_runner.rs L752-L759](https://github.com/linebender/xilem/blob/1d3c28180377af3482bfabdd34382b91c20b40da/masonry_winit/src/event_loop_runner.rs#L752-L759)).
4. **Snapping that ignores scale.** Positions round to whole pixels with no display scale, and text is laid out at scale 1.0
   ([layout.rs L519-L536](https://github.com/linebender/xilem/blob/1d3c28180377af3482bfabdd34382b91c20b40da/masonry_core/src/passes/layout.rs#L519-L536),
   [label.rs L434-L436](https://github.com/linebender/xilem/blob/1d3c28180377af3482bfabdd34382b91c20b40da/masonry/src/widgets/label.rs#L434-L436)).
5. **One-shot flex sizing.** `Flex` has no separate grow and shrink
   ([flex.rs L42-L43](https://github.com/linebender/xilem/blob/1d3c28180377af3482bfabdd34382b91c20b40da/masonry/src/widgets/flex.rs#L42-L43)).
   This differs from the flex rules that Tailwind-like markup expects.
6. **A single writing mode.** Layout assumes horizontal, top-to-bottom text
   ([masonry_concepts.md L293-L300](https://github.com/linebender/xilem/blob/1d3c28180377af3482bfabdd34382b91c20b40da/masonry_core/src/doc/masonry_concepts.md#L293-L300)).
7. **Depending on unstable neighbours.** The `imaging` family is at version 0.0.x and its documentation says to "expect
   breaking changes" ([docs.rs imaging 0.0.3](https://docs.rs/imaging/0.0.3/imaging/), read 2026-12-21).
   Masonry also needs Rust 1.100
   ([Cargo.toml L39](https://github.com/linebender/xilem/blob/1d3c28180377af3482bfabdd34382b91c20b40da/Cargo.toml#L39)).
8. **Documentation that trails code.** The pass guide and the architecture diagram still name Vello where the code uses
   `imaging` ([pass_system.md L230-L231](https://github.com/linebender/xilem/blob/1d3c28180377af3482bfabdd34382b91c20b40da/masonry_core/src/doc/pass_system.md#L230-L231)).

## Not verified

- Whether `masonry_core` compiles for wasm32 today. CI excludes it, I did not build it, and I did not find why CI excludes it.
- iOS. I found no iOS target in the CI workflow and read nothing about iOS.
- Whether Parley, Skrifa, AccessKit, Peniko, Kurbo, `vello_cpu` or `glifo` can build without `std`. I did not read their
  sources.
- Whether `imaging` builds without `std`. Its documentation says so. I did not test it.
- How Vello and Vello CPU rasterise a scene or a glyph. I did not read them.
- How `imaging_vello::VelloRenderer` uses the CPU adapter it depends on.
- Whether `imaging` has Skia and tiny-skia renderer crates on crates.io. Its documentation names them. I did not check.
- Why crates.io lists `tree_arena` 0.3.0 while the repository manifest at this revision says 0.2.0.
- The `masonry_android_view` backend. It lives in another repository that I did not read.
- A command-line mode for headless pictures. The harness I read is a Rust API.

## Sources

All GitHub links are at commit `1d3c28180377af3482bfabdd34382b91c20b40da`. Web pages were read on 2026-12-21.

- Repository and commit read: https://github.com/linebender/xilem at https://github.com/linebender/xilem/commit/1d3c28180377af3482bfabdd34382b91c20b40da (shallow sparse clone at `/tmp/inuit-research-masonry`, deleted after this study)
- Workspace manifest, architecture and CI: `Cargo.toml`, `ARCHITECTURE.md`, `.github/workflows/ci.yml`
- `masonry_core`: `Cargo.toml`, `src/lib.rs`, `src/app/render_root.rs`, `src/app/visual_layers.rs`, `src/core/widget.rs`, `src/core/widget_paint.rs`, `src/core/widget_state.rs`, `src/core/widget_pod.rs`, `src/core/widget_arena.rs`, `src/core/widget_ref.rs`, `src/core/widget_tag.rs`, `src/core/text.rs`, `src/core/text_accessibility.rs`, `src/core/selector.rs`, `src/core/property_stack.rs`, `src/layout/len_req.rs`, `src/layout/length.rs`, `src/passes/mod.rs`, `src/passes/paint.rs`, `src/passes/layout.rs`, `src/passes/compose.rs`, `src/passes/event.rs`, `src/passes/update.rs`, `src/passes/accessibility.rs`, `src/doc/masonry_concepts.md`, `src/doc/pass_system.md`, `src/util.rs`
- `masonry`: `Cargo.toml`, `README.md`, `ARCHITECTURE.md`, `LICENSE`, `src/lib.rs`, `src/widgets/label.rs`, `src/widgets/flex.rs`, `src/widgets/grid.rs`, `src/widgets/svg.rs`, `src/widgets/image.rs`
- `masonry_testing`: `Cargo.toml`, `README.md`, `src/lib.rs`, `src/harness.rs`, `src/screenshots.rs`
- `masonry_winit`: `Cargo.toml`, `README.md`, `src/event_loop_runner.rs`, `src/vello_util.rs`
- `tree_arena`: `Cargo.toml`, `README.md`, `src/lib.rs`
- `xilem_core`: `src/view.rs`, `src/view_ctx.rs`, `src/view_sequence.rs`, `src/view_sequences/impl_vec.rs`
- `xilem_masonry`: `src/view_ctx.rs`, `src/masonry_root.rs`, `src/pod.rs`, `src/widget_view.rs`, `src/view/button.rs`
- crates.io API: https://crates.io/api/v1/crates/masonry and the same path for `masonry_core`, `masonry_testing`, `masonry_winit`, `tree_arena`, `xilem`, `imaging`, `imaging_vello`, `imaging_wgpu` and `imaging_vello_cpu`, plus the `/dependencies` endpoint of each Masonry and imaging crate
- https://docs.rs/imaging/0.0.3/imaging/, https://docs.rs/imaging_vello/0.0.4/imaging_vello/struct.VelloRenderer.html and https://docs.rs/imaging_vello_cpu/0.0.4/imaging_vello_cpu/struct.VelloCpuRenderer.html
