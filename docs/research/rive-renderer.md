# The Rive Renderer and Pixel Local Storage

The Rive Renderer is the GPU renderer inside `rive-runtime`, Rive's C++ runtime
for `.riv` files. It draws every path in one pass by keeping four small values per
pixel in pixel local storage: the color drawn so far, a clip value, a scratch
color and a coverage count tagged with a path ID [constants.glsl L322-L327][rv-planes].
Where the hardware orders the fragments of one pixel, each fragment of a path
reads and updates those values in draw order, so overlapping paths blend correctly
without intermediate textures [draw_raster_order_path.frag L38-L215][rv-ro-frag].
Where no hardware supports that, the renderer falls back to stencil and
multisampling [render_context.cpp L460-L487][rv-select]. This study reads the
`renderer` directory and the text code of `rive-app/rive-runtime` at one commit.

## Facts

| Item | Value |
| --- | --- |
| Repository | `rive-app/rive-runtime`. Renderer in `renderer/`, text in `src/text/` [README L9-L16][rv-readme] |
| Revision read | `3ac9327a24b65acb40f04465ef6709948a7309b7` on `main`, committed 2026-12-21T02:11:30Z (`git log -1 --format=%cI`) |
| License | MIT. `LICENSE` begins "MIT License, Copyright (c) 2020 Rive" and grants permission to use, copy, modify and sell copies of the software [LICENSE][rv-license]. One shader file carries Google's BSD header because it was imported from Skia [tessellate.glsl L1-L11][rv-tess-header] |
| Latest version | The annotated tag `runtime-v0.1.1002` points at the commit read (`git ls-remote`), so this revision is the newest tagged release |
| Rust version | None. The runtime needs a C++17 toolchain [README L44][rv-readme-cpp17]. Exceptions and RTTI are off by default in its build [rive_build_config.lua L106-L109][rv-build], [rive_build_config.lua L270-L276][rv-build] |
| Size | 4,873 files outside `tests/`. The renderer's `src` and `include` hold 130,019 lines of C++ without the vendored WebGPU port, `glad`, the Vulkan bootstrap and `path_fiddle`; the WebGPU port adds 15,454 lines; the shader sources are 11,433 lines of GLSL and Metal. The runtime outside the renderer holds 370,060 lines of C++, of which `src/text` is 81,482. Measured with `wc -l` on a sparse clone of 38 MB |

## Lessons for Inuit

Inuit's software rasterizer can use the same per-pixel idea without the hardware:
keep a coverage count and a path ID for each pixel, add signed winding for every
edge that touches the pixel, and blend the path's color over the pixel when the
last fragment of that path arrives, so many paths fill in one pass and the
coverage buffer never has to be cleared between paths [draw_raster_order_path.frag L43-L215][rv-ro-frag],
[gpu.hpp L91-L111][rv-pathid]. Inuit's GPU backends should state what they can
guarantee for fragments of one pixel and pick the mode from that, as Rive does with
its four interlock modes [gpu.hpp L1100-L1111][rv-interlock]. A renderer that runs
in a guest with no GPU needs the stencil and multisample fallback less than a
plain CPU path, because neither exists there [render_context.cpp L505-L525][rv-fallback].
Rive draws text as glyph outlines, which needs no glyph texture but costs
tessellation every frame; Inuit should compare that with an atlas before choosing
[text.cpp L1177-L1215][rv-text-glyphs]. Rive sorts draws into groups whose bounds
do not overlap before it batches them, which is CPU work Inuit can copy
[intersection_board.hpp L14-L33][rv-interboard]. Rive records a frame into a
command stream without a GPU and replays it later, which is a model for Inuit's
headless mode [ore_deferred_context.hpp L27-L30][rv-deferred].

## Drawing

### One pass, one coverage count per pixel

- The pixel local storage has four planes: color, clip, scratch color and
  coverage [constants.glsl L322-L327][rv-planes]. The coverage plane holds a
  pair of 16-bit floats, the accumulated count and the path ID
  [draw_raster_order_path.frag L43-L46][rv-ro-frag].
- A fragment of a path reads the pair. If the ID belongs to an older path, the
  count starts again at zero; otherwise it continues. The fragment adds its own
  signed coverage and writes the pair back [draw_raster_order_path.frag L43-L62][rv-ro-frag].
- The count becomes coverage: its absolute value for a winding fill, a parity
  rule for even-odd fills, capped at one [draw_raster_order_path.frag L64-L83][rv-ro-frag].
  A clip value and a clip rectangle reduce the coverage
  [draw_raster_order_path.frag L85-L160][rv-ro-frag].
- The first fragment of a path at a pixel copies the destination color into the
  scratch plane; every fragment then blends its color, multiplied by coverage,
  over that color in the color plane [draw_raster_order_path.frag L162-L215][rv-ro-frag].
- Because the backend runs the fragments of one pixel in draw order in raster
  ordering mode, the result equals painting the paths one after another, and no
  path needs an intermediate texture. The shader marks the region with
  `PLS_INTERLOCK_BEGIN` and `END` [draw_raster_order_path.frag L38-L41][rv-ro-frag].
  Raster ordering and the clockwise mode need no barriers between draws
  [render_context.cpp L2172-L2176][rv-barriers].

### Path IDs

Every path in a frame gets an ID that is stored as a 16-bit float next to the
coverage count. A pixel keeps the count of the path that last touched it, so
paths can be drawn one after another without clearing the coverage plane. The
comment notes that the ID cannot be a NaN or a denormal in fp16, which bounds the
number of paths per pass [gpu.hpp L91-L111][rv-pathid].

### Curves are tessellated on the GPU

- A separate pass tessellates curves "into a texture with a vertex and fragment
  shader" [tessellate.glsl L13][rv-tess-header]. A backend may instead run a
  compute shader that writes the segments to a buffer; D3D does this
  [gpu.hpp L119-L134][rv-tess-target], [render_context_d3d_impl.cpp L563][rv-d3d11].
- Curves are cut in parametric space until each segment lies within a quarter
  pixel of the curve, and in polar space until the outset edge of a stroke is
  within an eighth of a pixel [gpu.hpp L66-L72][rv-precision].
- The stroke tessellation was imported from Skia's stroke tessellation shader
  [tessellate.glsl L1-L11][rv-tess-header].
- A fill is drawn as a fan from the contour's midpoint, or as its outer curves
  plus a triangulated interior. The interior triangulation is CPU work that is
  only worth its cost on large fills, so a controller admits it by area and by a
  per-frame time budget of 2 ms [gpu.hpp L814-L825][rv-drawtype],
  [triangulation_controller.hpp L12-L39][rv-tri].

### How fragments of one pixel are ordered

| Mode | What keeps fragments in draw order | Where it is used |
| --- | --- | --- |
| `rasterOrdering` | The hardware processes fragments of a pixel in draw order: framebuffer fetch, programmable blending, rasterizer ordered views, or a subpass self-dependency [gpu.hpp L1100-L1103][rv-interlock] | Chosen first when the backend reports it [render_context.cpp L473-L481][rv-select] |
| `atomics` | Each fragment takes the coverage with an atomic maximum and adds to it; the path ID sits in the high bits, so the first fragment of a new path also resolves the previous path [atomic_draw.glsl L815-L850][rv-atomic]. Coverage is 6:11 fixed point [constants.glsl L415-L425][rv-fixed] | Chosen when raster ordering is missing or switched off [render_context.cpp L482-L485][rv-select] |
| `clockwise` | Winding is replaced by a clockwise rule and raster ordering hardware [gpu.hpp L1105-L1109][rv-interlock] | Only when the frame asks for it [render_context.cpp L467-L472][rv-select] |
| `depthStencil` | No pixel local storage. A "fast" path is almost a single pass with borrowed coverage; the "slow" path is stencil-then-cover [gpu.hpp L830-L863][rv-drawtype] | Forced when multisampling is requested or when no other mode is supported [render_context.cpp L463-L466][rv-select], [render_context.cpp L486-L487][rv-select] |

### Which processors and APIs offer pixel local storage

| API | What the code checks | Source |
| --- | --- | --- |
| Vulkan | Raster ordering needs `rasterizationOrderColorAttachmentAccess`. Atomics need `fragmentStoresAndAtomics`. The clockwise mode needs `fragmentShaderPixelInterlock`. Qualcomm's raster ordering is slow, so atomics are used there; ARM and Imagination keep raster ordering through a subpass self-dependency | [render_context_vulkan_impl.cpp L1215-L1249][rv-vk], [render_context_vulkan_impl.cpp L1290-L1324][rv-vk] |
| Metal | Programmable blending, which is a framebuffer read, on GPUs of the Apple family. The simulator cannot read the framebuffer, so it uses atomics | [render_context_metal_impl.mm L608-L635][rv-metal] |
| D3D11 and D3D12 | Rasterizer ordered views give raster ordering; atomics are always available | [render_context_d3d_impl.cpp L566-L569][rv-d3d11], [render_context_d3d12_impl.cpp L718-L721][rv-d3d12] |
| OpenGL ES and WebGL | On Android, `EXT_shader_pixel_local_storage` with a framebuffer fetch extension; in browsers, `ANGLE_shader_pixel_local_storage_coherent`, except on Adreno; on desktop GL, `ARB_shader_image_load_store`. The first two give raster ordering, the image store gives atomics and also raster ordering where a fragment interlock extension exists | [render_context_gl_impl.cpp L4021-L4073][rv-gl-select], [pls_impl_ext_native.cpp L83-L92][rv-gl-ext], [pls_impl_webgl.cpp L238-L247][rv-gl-webgl], [pls_impl_rw_texture.cpp L40-L52][rv-gl-rw] |
| WebGPU | Raster ordering if the underlying Vulkan or GL extension is present, otherwise atomics when the device allows three storage buffers per stage, otherwise the stencil fallback | [render_context_webgpu_impl.hpp L39-L50][rv-wgpu-hpp], [render_context_webgpu_impl.cpp L1945-L1961][rv-wgpu], [render_context_webgpu_impl.cpp L2001-L2006][rv-wgpu] |

Rive's own documentation lists, for the GL backend, the tiers it selects between:
Pixel Local Storage, Fragment Shader Interlock, R/W texture or
`EXT_shader_pixel_local_storage`, then MSAA on minimal drivers
[rive.app/docs/runtimes/cpp/renderers][docs-renderers].

### The fallback

When no interlock mode is supported, the frame is drawn with the stencil buffer
and 4x multisampling, and the runtime prints a warning once
[render_context.cpp L505-L525][rv-fallback]. In this mode overlapping draws
cannot be reordered, because each pass depends on the depth and stencil buffers
left by the previous pass [render_context.cpp L2178-L2190][rv-ds].

### Images and gradients

Images are drawn as rectangular paths with an image paint, except in atomic
mode, which draws them as instanced rectangles. Image meshes are drawn from
vertex and index buffers [draw.hpp L626-L629][rv-draw-image], [draw.hpp L673-L701][rv-draw-image].
Gradients are rendered into a ramp 512 pixels wide and sampled from there
[gpu.hpp L136-L140][rv-grad].

### Batching

Before a flush, the draws are sorted by a group of draws whose bounds do not
overlap, then by draw type, texture, scissor, blend mode, contents and subpass,
so that non-overlapping draws of the same kind are batched together
[render_context.cpp L1836-L1881][rv-sort]. An intersection board assigns each
draw to a group from the groups of the rectangles it meets
[intersection_board.hpp L14-L33][rv-interboard].

### Shaders

The shaders are written once in a GLSL dialect and converted to Metal Shading
Language, HLSL, SPIR-V and WGSL when the runtime is built. A Metal library is
embedded as a C array, and SPIR-V binaries are written into headers
[ore_context.hpp L49-L57][rv-ore], [Makefile L64-L78][rv-makefile], [rebuild_shaders.sh L27-L30][rv-rebuild].
The default is to compile pipelines asynchronously, and the Metal backend compiles
them on a background thread [shader_compilation_mode.hpp L9-L17][rv-shader-mode],
[background_shader_compiler.mm L46-L58][rv-bg-compiler].

## Text and layout

Text is drawn as vector outlines, not from a glyph atlas.

- The text code fetches each glyph's outline as a `RawPath` and appends it to one
  path per text style. That path is drawn with the non-zero fill rule
  [text.cpp L1177-L1215][rv-text-glyphs], [text.cpp L1563-L1605][rv-text-glyphs].
- Color glyphs such as emoji are drawn one at a time as images
  [text.cpp L1612-L1664][rv-text-glyphs].
- A font keeps a cache of glyph paths [font_hb.cpp L1425-L1466][rv-font-hb].
  Outlines come from HarfBuzz through `hb_font_draw_glyph` [font_hb.cpp L1479-L1489][rv-font-hb].
- Line breaking and shaping live in `src/text`, which has 81,482 lines; the
  renderer knows nothing about them. Layout code lives in `src/layout`. I did not
  read the layout algorithm.

## Element tree

This section does not apply to the renderer. The renderer receives calls on an
abstract `Renderer` interface: save, restore, transform, draw path, clip path,
draw image and draw image mesh [renderer.hpp L338-L366][rv-renderer-iface].
`RiveRenderer` implements that interface on top of the pixel local storage
context [rive_renderer.hpp L23-L54][rv-rive-renderer]. The artboard, its shapes
and its state machines live in the runtime; `Artboard::draw` and `advance` are
the calls that produce the draw commands [artboard.hpp L990-L1058][rv-artboard].

## Input

This section does not apply to the renderer. Pointer events go to the state
machine, for example `sm->pointerMove(pt)`, and the state machine wakes the
artboard so that it is drawn again [rive.app/docs/runtimes/cpp/rendering-loop][docs-loop].

## Headless rendering

Rive's tests render offscreen on every backend through an
`OffscreenRenderTarget` that is both a render target and a render image
[offscreen_render_target.hpp L26-L60][rv-offscreen]. The golden test runner
reads pixels back at the end of a frame, includes a PNG writer and can run
headless [goldens.cpp L139-L147][rv-goldens], [goldens.cpp L335-L336][rv-goldens],
[write_png_file.hpp L16-L28][rv-png]. A separate layer records a frame into an
ordered command stream with no GPU at record time and replays it on a real
context later [ore_deferred_context.hpp L27-L30][rv-deferred].

## Phones, embedded devices and no_std

| Need | What provides it | Source |
| --- | --- | --- |
| A GPU API library | Metal on Apple systems; Vulkan through `vkGetInstanceProcAddr`; D3D11 or D3D12 on Windows; OpenGL ES or WebGL 2 through the GL backend | [README L24-L25][rv-readme], [docs][docs-renderers] |
| A driver and a compositor | The application owns presentation: it passes a command buffer and keeps the swap chain. "Rive does not present" on Metal | [render_context.hpp L272-L292][rv-rc], [docs][docs-renderers] |
| An operating system | Threads for the background shader compiler. The runtime outside the renderer also opens threads and sockets | [background_shader_compiler.mm L46-L58][rv-bg-compiler], [scene_child_posix.cpp L98-L127][rv-scene-child] |

Nothing in `rive-runtime` builds without a standard library. It is C++17 that
includes `<memory>`, `<mutex>`, `<string>`, `<unordered_map>` and `<vector>`
[ore_context.hpp L7-L18][rv-ore], and it depends on HarfBuzz for text.
Exceptions and RTTI are off by default, which removes two obstacles, but the code
still allocates through the standard library everywhere. The parts that could be
ported to `no_std` with `alloc` are the CPU pieces: path storage in `RawPath`,
the sort keys, the intersection board and the triangulation controller. The
renderer has no software rasterizer; SwiftShader appears only in a test tool
[path_fiddle.cpp L71][rv-pathfiddle].

## What Inuit should borrow

- The coverage count with a path ID, as a CPU algorithm: a per-pixel signed
  count and ID let a software rasterizer fill many paths in one pass without
  clearing between them [draw_raster_order_path.frag L43-L62][rv-ro-frag].
- A table of what each backend guarantees for fragments of one pixel, and a
  named choice per frame with a named fallback [gpu.hpp L1100-L1111][rv-interlock],
  [render_context.cpp L460-L487][rv-select].
- A time budget for optional CPU work such as interior triangulation, tuned
  from frame to frame [triangulation_controller.hpp L12-L39][rv-tri].
- Grouping draws whose bounds do not overlap before batching them
  [intersection_board.hpp L14-L33][rv-interboard].
- Compiling shaders ahead and embedding them, with pipelines compiled
  asynchronously by default [Makefile L64-L78][rv-makefile], [shader_compilation_mode.hpp L9-L17][rv-shader-mode].
- Recording a frame without a GPU and replaying it later, as the shape of
  Inuit's headless mode [ore_deferred_context.hpp L27-L30][rv-deferred].

## What Inuit should avoid

- Depending on pixel local storage or raster ordering. Without them Rive needs
  multisampling and a stencil buffer, and a guest with no GPU has neither
  [render_context.cpp L505-L525][rv-fallback].
- Vendor workarounds spread through the backends, such as the rules for Qualcomm,
  PowerVR and Adreno. Inuit should keep such rules in one table per backend
  [render_context_vulkan_impl.cpp L1290-L1324][rv-vk], [render_context_gl_impl.cpp L3995-L4019][rv-gl-select].
- Drawing every glyph as an outline. It moves text into the tessellator every
  frame and gives no place for a bitmap font [text.cpp L1177-L1215][rv-text-glyphs].
- A C++17 code base of 130,019 lines for the renderer plus 11,433 lines of
  shaders, bound to HarfBuzz and the standard library.

## Not verified

- The three design documents that `gpu.hpp` links, on the main algorithm and on
  batching paths and strokes. Each asks for a Google sign-in, so I could not read
  them [gpu.hpp L41-L51][rv-gpu-header].
- The text layout algorithm in `src/layout` and the line breaker in `src/text`.
- Whether the `ore` layer replaces the older backend code or runs beside it.
  Both are present at this revision.
- Nothing was built or run. The capability rules were read in source, not tested
  on devices.
- From `tests/` I read only the offscreen target, the golden runner and the PNG
  writer.

## Sources

All GitHub links are pinned to `3ac9327a24b65acb40f04465ef6709948a7309b7`. The web
pages were read on 2026-12-21. The source came from a shallow, blobless, sparse
clone without `third_party/`, with only `tests/common` and `tests/goldens` from
`tests/`, 38 MB in total.

[rv-readme]: https://github.com/rive-app/rive-runtime/blob/3ac9327a24b65acb40f04465ef6709948a7309b7/README.md#L9-L44
[rv-readme-cpp17]: https://github.com/rive-app/rive-runtime/blob/3ac9327a24b65acb40f04465ef6709948a7309b7/README.md#L44
[rv-license]: https://github.com/rive-app/rive-runtime/blob/3ac9327a24b65acb40f04465ef6709948a7309b7/LICENSE
[rv-build]: https://github.com/rive-app/rive-runtime/blob/3ac9327a24b65acb40f04465ef6709948a7309b7/build/rive_build_config.lua#L106-L276
[rv-gpu-header]: https://github.com/rive-app/rive-runtime/blob/3ac9327a24b65acb40f04465ef6709948a7309b7/renderer/include/rive/renderer/gpu.hpp#L41-L51
[rv-planes]: https://github.com/rive-app/rive-runtime/blob/3ac9327a24b65acb40f04465ef6709948a7309b7/renderer/src/shaders/constants.glsl#L322-L327
[rv-fixed]: https://github.com/rive-app/rive-runtime/blob/3ac9327a24b65acb40f04465ef6709948a7309b7/renderer/src/shaders/constants.glsl#L415-L425
[rv-ro-frag]: https://github.com/rive-app/rive-runtime/blob/3ac9327a24b65acb40f04465ef6709948a7309b7/renderer/src/shaders/draw_raster_order_path.frag#L7-L215
[rv-atomic]: https://github.com/rive-app/rive-runtime/blob/3ac9327a24b65acb40f04465ef6709948a7309b7/renderer/src/shaders/atomic_draw.glsl#L815-L850
[rv-select]: https://github.com/rive-app/rive-runtime/blob/3ac9327a24b65acb40f04465ef6709948a7309b7/renderer/src/render_context.cpp#L460-L525
[rv-barriers]: https://github.com/rive-app/rive-runtime/blob/3ac9327a24b65acb40f04465ef6709948a7309b7/renderer/src/render_context.cpp#L2172-L2176
[rv-ds]: https://github.com/rive-app/rive-runtime/blob/3ac9327a24b65acb40f04465ef6709948a7309b7/renderer/src/render_context.cpp#L2178-L2190
[rv-fallback]: https://github.com/rive-app/rive-runtime/blob/3ac9327a24b65acb40f04465ef6709948a7309b7/renderer/src/render_context.cpp#L505-L525
[rv-sort]: https://github.com/rive-app/rive-runtime/blob/3ac9327a24b65acb40f04465ef6709948a7309b7/renderer/src/render_context.cpp#L1836-L1881
[rv-pathid]: https://github.com/rive-app/rive-runtime/blob/3ac9327a24b65acb40f04465ef6709948a7309b7/renderer/include/rive/renderer/gpu.hpp#L91-L111
[rv-interlock]: https://github.com/rive-app/rive-runtime/blob/3ac9327a24b65acb40f04465ef6709948a7309b7/renderer/include/rive/renderer/gpu.hpp#L1100-L1111
[rv-tess-header]: https://github.com/rive-app/rive-runtime/blob/3ac9327a24b65acb40f04465ef6709948a7309b7/renderer/src/shaders/tessellate.glsl#L1-L13
[rv-tess-target]: https://github.com/rive-app/rive-runtime/blob/3ac9327a24b65acb40f04465ef6709948a7309b7/renderer/include/rive/renderer/gpu.hpp#L119-L134
[rv-precision]: https://github.com/rive-app/rive-runtime/blob/3ac9327a24b65acb40f04465ef6709948a7309b7/renderer/include/rive/renderer/gpu.hpp#L66-L72
[rv-drawtype]: https://github.com/rive-app/rive-runtime/blob/3ac9327a24b65acb40f04465ef6709948a7309b7/renderer/include/rive/renderer/gpu.hpp#L814-L863
[rv-tri]: https://github.com/rive-app/rive-runtime/blob/3ac9327a24b65acb40f04465ef6709948a7309b7/renderer/include/rive/renderer/triangulation_controller.hpp#L12-L39
[rv-interboard]: https://github.com/rive-app/rive-runtime/blob/3ac9327a24b65acb40f04465ef6709948a7309b7/renderer/src/intersection_board.hpp#L14-L33
[rv-vk]: https://github.com/rive-app/rive-runtime/blob/3ac9327a24b65acb40f04465ef6709948a7309b7/renderer/src/vulkan/render_context_vulkan_impl.cpp#L1215-L1324
[rv-metal]: https://github.com/rive-app/rive-runtime/blob/3ac9327a24b65acb40f04465ef6709948a7309b7/renderer/src/metal/render_context_metal_impl.mm#L608-L635
[rv-d3d11]: https://github.com/rive-app/rive-runtime/blob/3ac9327a24b65acb40f04465ef6709948a7309b7/renderer/src/d3d11/render_context_d3d_impl.cpp#L560-L572
[rv-d3d12]: https://github.com/rive-app/rive-runtime/blob/3ac9327a24b65acb40f04465ef6709948a7309b7/renderer/src/d3d12/render_context_d3d12_impl.cpp#L715-L723
[rv-gl-select]: https://github.com/rive-app/rive-runtime/blob/3ac9327a24b65acb40f04465ef6709948a7309b7/renderer/src/gl/render_context_gl_impl.cpp#L3995-L4073
[rv-gl-ext]: https://github.com/rive-app/rive-runtime/blob/3ac9327a24b65acb40f04465ef6709948a7309b7/renderer/src/gl/pls_impl_ext_native.cpp#L83-L92
[rv-gl-webgl]: https://github.com/rive-app/rive-runtime/blob/3ac9327a24b65acb40f04465ef6709948a7309b7/renderer/src/gl/pls_impl_webgl.cpp#L238-L247
[rv-gl-rw]: https://github.com/rive-app/rive-runtime/blob/3ac9327a24b65acb40f04465ef6709948a7309b7/renderer/src/gl/pls_impl_rw_texture.cpp#L40-L52
[rv-wgpu-hpp]: https://github.com/rive-app/rive-runtime/blob/3ac9327a24b65acb40f04465ef6709948a7309b7/renderer/include/rive/renderer/webgpu/render_context_webgpu_impl.hpp#L39-L50
[rv-wgpu]: https://github.com/rive-app/rive-runtime/blob/3ac9327a24b65acb40f04465ef6709948a7309b7/renderer/src/webgpu/render_context_webgpu_impl.cpp#L1945-L2006
[rv-draw-image]: https://github.com/rive-app/rive-runtime/blob/3ac9327a24b65acb40f04465ef6709948a7309b7/renderer/include/rive/renderer/draw.hpp#L626-L701
[rv-grad]: https://github.com/rive-app/rive-runtime/blob/3ac9327a24b65acb40f04465ef6709948a7309b7/renderer/include/rive/renderer/gpu.hpp#L136-L140
[rv-makefile]: https://github.com/rive-app/rive-runtime/blob/3ac9327a24b65acb40f04465ef6709948a7309b7/renderer/src/shaders/Makefile#L64-L78
[rv-rebuild]: https://github.com/rive-app/rive-runtime/blob/3ac9327a24b65acb40f04465ef6709948a7309b7/build/rebuild_shaders.sh#L27-L30
[rv-shader-mode]: https://github.com/rive-app/rive-runtime/blob/3ac9327a24b65acb40f04465ef6709948a7309b7/renderer/include/rive/renderer/shader_compilation_mode.hpp#L9-L17
[rv-bg-compiler]: https://github.com/rive-app/rive-runtime/blob/3ac9327a24b65acb40f04465ef6709948a7309b7/renderer/src/metal/background_shader_compiler.mm#L46-L58
[rv-text-glyphs]: https://github.com/rive-app/rive-runtime/blob/3ac9327a24b65acb40f04465ef6709948a7309b7/src/text/text.cpp#L1177-L1664
[rv-font-hb]: https://github.com/rive-app/rive-runtime/blob/3ac9327a24b65acb40f04465ef6709948a7309b7/src/text/font_hb.cpp#L1425-L1489
[rv-renderer-iface]: https://github.com/rive-app/rive-runtime/blob/3ac9327a24b65acb40f04465ef6709948a7309b7/include/rive/renderer.hpp#L338-L366
[rv-rive-renderer]: https://github.com/rive-app/rive-runtime/blob/3ac9327a24b65acb40f04465ef6709948a7309b7/renderer/include/rive/renderer/rive_renderer.hpp#L23-L54
[rv-artboard]: https://github.com/rive-app/rive-runtime/blob/3ac9327a24b65acb40f04465ef6709948a7309b7/include/rive/artboard.hpp#L990-L1058
[rv-offscreen]: https://github.com/rive-app/rive-runtime/blob/3ac9327a24b65acb40f04465ef6709948a7309b7/tests/common/offscreen_render_target.hpp#L26-L60
[rv-goldens]: https://github.com/rive-app/rive-runtime/blob/3ac9327a24b65acb40f04465ef6709948a7309b7/tests/goldens/goldens.cpp#L139-L336
[rv-png]: https://github.com/rive-app/rive-runtime/blob/3ac9327a24b65acb40f04465ef6709948a7309b7/tests/common/write_png_file.hpp#L16-L28
[rv-deferred]: https://github.com/rive-app/rive-runtime/blob/3ac9327a24b65acb40f04465ef6709948a7309b7/renderer/include/rive/renderer/ore/cmd/ore_deferred_context.hpp#L27-L30
[rv-rc]: https://github.com/rive-app/rive-runtime/blob/3ac9327a24b65acb40f04465ef6709948a7309b7/renderer/include/rive/renderer/render_context.hpp#L272-L292
[rv-ore]: https://github.com/rive-app/rive-runtime/blob/3ac9327a24b65acb40f04465ef6709948a7309b7/renderer/include/rive/renderer/ore/ore_context.hpp#L7-L57
[rv-scene-child]: https://github.com/rive-app/rive-runtime/blob/3ac9327a24b65acb40f04465ef6709948a7309b7/renderer/src/scene_child_posix.cpp#L98-L127
[rv-pathfiddle]: https://github.com/rive-app/rive-runtime/blob/3ac9327a24b65acb40f04465ef6709948a7309b7/renderer/path_fiddle/path_fiddle.cpp#L71
[docs-renderers]: https://rive.app/docs/runtimes/cpp/renderers
[docs-loop]: https://rive.app/docs/runtimes/cpp/rendering-loop
