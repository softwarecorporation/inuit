# Impeller: Flutter's renderer

Impeller is the renderer inside Flutter's C++ engine. It replaced Skia's GPU
backend. It is the only renderer on iOS and the default on Android, macOS,
Linux and Windows [README][imp-readme-matrix], [docs.flutter.dev][docs-impeller].
It draws Flutter's display lists with a fixed set of shaders compiled when the
engine is built, turns paths into triangle strips on the CPU, rasterizes glyphs
into an atlas on the CPU, and has no software rasterizer [faq][imp-faq-software].
This study reads `engine/src/flutter/impeller` and its documents in
`flutter/flutter` at one commit.

## Facts

| Item | Value |
| --- | --- |
| Repository | `flutter/flutter`. Code in `engine/src/flutter/impeller`, documents in `docs/engine/impeller/docs` [README][imp-readme] |
| Revision read | `9f07eecb23365e639c97ba0555312f8e4647d3fe` on `master`, committed 2026-12-21T07:00:26Z (`git log -1 --format=%cI`) |
| License | BSD-3-Clause. `LICENSE` begins "Redistribution and use in source and binary forms, with or without modification, are permitted provided that the following conditions are met", Copyright 2014 The Flutter Authors. The root also holds `PATENT_GRANT`, a patent grant from Google [LICENSE][imp-license], [PATENT_GRANT][imp-patent] |
| Latest version | docs.flutter.dev says its pages reflect Flutter 3.50 and were last updated 2026-08-21. The newest row of the availability matrix in the Impeller README is release 3.47 [docs.flutter.dev][docs-impeller], [README L174-L182][imp-readme-matrix] |
| Rust version | None. Impeller is C++ and its shaders are GLSL 4.60 [README L120-L126][imp-readme-pipeline] |
| Size | 1,244 files under `impeller`, 1,123 of them code; 196,793 lines in code files; 118,569 lines without tests, playground, golden tests and fixtures. Of those: `renderer` 43,027, `entity` 26,058, `toolkit` 11,905, `compiler` 9,333, `geometry` 9,148, `display_list` 7,503 lines. Measured with `wc -l` on the checkout. The FAQ's "around 100 KB per architecture" of binary size was not measured [faq L122][imp-faq-100kb] |

## Lessons for Inuit

Inuit can compile its shaders when Inuit is built, embed the compiled blobs and
create every pipeline at startup, so no frame waits for a shader compiler, as
Impeller does [README][imp-readme-pipeline]. A renderer that must also run in a
guest with no GPU should keep the CPU work Impeller already does, turning curves
into triangle strips with Wang's formula, turning strokes into strips and
rasterizing glyphs into an A8 atlas, and give that same vertex data to its
software rasterizer [fill_path_geometry.cc][imp-fillpath], [typographer_context_skia.cc][imp-glyph-raster].
Impeller never fills pixels on the CPU and Flutter refuses to run it with
software rendering, so Inuit has to add the stage Impeller lacks [shell.cc][imp-shell].
A CPU rasterizer can draw a non-convex path the way Impeller's stencil pass does,
with a per-pixel winding count instead of a stencil buffer [color_source_contents.h][imp-csc].
Opacity that is only alpha can be multiplied into each draw instead of opening an
offscreen layer [canvas.cc][imp-canvas-savelayer]. Impeller keeps a small hardware
interface with one backend behind it on each platform, and Inuit can put its
software path behind a similar interface [context.h][imp-context].

## Drawing

Flutter's Skia renderer built shaders at run time, which stalled the first run of
each screen, and warm-up passes, packaged shader caches and training runs did not
remove the stalls [faq L138-L230][imp-faq-why]. Impeller's answer is to write
every shader by hand, compile it when the engine is built and package it. The FAQ
counts "a bounded set of shaders (< 50)" and says no shader is generated,
reflected or compiled at run time [faq L260][imp-faq-shaders]. The entity build
target at this revision lists 57 shader files, plus 5 for storage-buffer gradients
and signed-distance fields, plus 2 for framebuffer blend [entity/BUILD.gn L7-L116][imp-build-entity].

### How shaders are compiled and packaged

- Shaders are written once in GLSL 4.60 and live in the source tree. At build
  time `impellerc` turns each shader into SPIR-V, then into Metal Shading
  Language, Vulkan SPIR-V or GLSL ES, and a reflector writes C++ translation units
  with the uniform structs and vertex layouts. `impellerc` "is never shipped into
  the binary or as an artifact" [README L48-L149][imp-readme-pipeline].
- The compiled Metal library is turned into a C array by `xxd.py` and linked into
  the engine [shaders_mtl.gni L54-L79][imp-gni-mtl], [embed_blob.gni L14-L35][imp-gni-embed].
  Vulkan and OpenGL ES get one shader archive built from the SPIR-V and GLSL
  [README L157-L163][imp-readme-pipeline].
- At run time the Metal backend loads the embedded bytes with
  `newLibraryWithData` [context_mtl.mm L232-L273][imp-ctx-mtl-lib]. The Vulkan
  and GLES backends open the archive and create one shader module per entry
  [shader_library_vk.cc L69-L77][imp-shaderlib-vk], [shader_library_gles.cc L69-L77][imp-shaderlib-gles].
- On OpenGL ES the driver still compiles and links the GLSL at run time; the
  source is fixed, not generated [pipeline_library_gles.cc L117-L150][imp-pipeline-gles].
- A specialization constant is a value fixed when the pipeline is built, such as
  whether the glyph atlas is A8. It removes branches without adding shader files
  [specialization_constants.md][imp-spec].

### Pipelines at startup

A pipeline is identified by `ContentContextOptions`: sample count, blend mode,
depth compare, stencil mode, primitive type, pixel format and three flags. Each
unique combination is one pipeline state object; the comment says a complex app
"may easily require building hundreds of PSOs in total" [content_context.h L31-L108][imp-cc-options].
The content context asks for its default pipelines when the context is created,
asynchronously, and the first frame may wait on them [content_context.cc L129-L144][imp-cc-default],
[content_context.cc L594-L616][imp-cc-default].

### What each backend needs at run time

| Layer | What it needs | Source |
| --- | --- | --- |
| Metal | A `MTLDevice` from `MTLCreateSystemDefaultDevice`, a command queue, the embedded shader library. Presentation needs a `CAMetalDrawable` from the embedder | [context_mtl.mm L275-L287][imp-ctx-mtl-device], [surface_mtl.mm L29-L38][imp-surface-mtl] |
| Vulkan | A `vkGetInstanceProcAddr` callback, shader blobs, a cache directory for the driver's pipeline cache, and optionally the embedder's own instance and device. It creates worker threads | [context_vk.h L99-L120][imp-ctxvk-settings], [vulkan_threading.md][imp-vkthreading] |
| OpenGL ES | A proc table resolved through `eglGetProcAddress` and a thread on which GL may run. Android loads `libandroid.so` and `libEGL.so` | [egl.cc L14][imp-egl], [standalone_gles.md][imp-standalone], [proc_table.cc L35-L36][imp-android-proctable] |
| Android choice | Vulkan if the device has Vulkan 1.1, Android API 29 and the extensions for hardware buffers; otherwise OpenGL ES 2.0 | [android.md][imp-android] |

### Curves and fills

- Curves are flattened on the CPU. Wang's formula gives the number of segments
  that keep every chord within a set distance of the curve; the tolerance is the
  largest scale of the current transform [wangs_formula.h L12-L24][imp-wang],
  [fill_path_geometry.cc L41-L50][imp-fillpath].
- A convex path becomes a triangle strip, or a triangle fan where the device
  supports primitive restart [fill_path_geometry.cc L41-L59][imp-fillpath].
- A non-convex path keeps its fill rule and is drawn in two draws: a stencil
  preparation draw with blend mode `kDst` and a clip pipeline that counts winding
  or parity, then a cover draw of the path's bounding rectangle with
  `kCoverCompare`. Both draws go to the same render pass [fill_path_geometry.cc L61-L76][imp-fillpath],
  [color_source_contents.h L121-L197][imp-csc].
- `libtess2` is linked, but at this revision only the C tessellator API and a
  benchmark call it; the renderer does not [tessellator_libtess.cc L85-L136][imp-libtess],
  [c/tessellator.cc L48][imp-libtess-c].
- Circles are a quad shaded by the distance to the center in the fragment shader,
  with a distance field for the stroke [circle_contents.cc L40-L68][imp-circle],
  [circle.frag L24-L49][imp-circle-frag].
- Every draw uses 4x multisampling where the device allows it; on desktop,
  signed-distance-field shading is on by default and on phones it is optional
  [docs.flutter.dev/perf/antialiasing][docs-antialiasing], [content_context.cc L539-L541][imp-cc-default].

### Strokes

A stroke becomes a triangle strip along the outline. Each segment is a box of
perpendiculars half the stroke width long, joins and caps fill the gaps, and
curves use only round joins between their chords [stroke_path_geometry.cc L55-L112][imp-stroke].
The result is marked `kPreventOverdraw`, which turns on a depth test so a pixel
is painted once [stroke_path_geometry.cc L792-L825][imp-stroke],
[color_source_contents.h L214-L220][imp-csc].

### Render passes and transparency

- The canvas keeps a stack of render targets. A `saveLayer` whose paint only
  sets alpha (source-over blend, no color filter, image filter or mask blur) and
  that has no backdrop does not create an offscreen texture: it multiplies the
  alpha into every draw below it [canvas.cc L1868-L1874][imp-canvas-savelayer],
  [paint.h L37-L44][imp-paint-peephole], [color_source_contents.cc L20-L44][imp-opacity].
- Any other `saveLayer` allocates an offscreen target as large as the layer's
  coverage, rounded out to pixels, and draws the layer into it. The target is
  created lazily when the first draw arrives [canvas.cc L2044-L2064][imp-canvas-savelayer],
  [inline_pass_context.cc L78-L152][imp-inline].
- A backdrop filter or an advanced blend must read the pixels already drawn. On
  Metal the multisample resolve texture can be read directly; elsewhere the pass
  ends, the backdrop is copied or flipped to a second texture, and a new pass
  starts [entity_pass_target.cc L20-L69][imp-flip], [context_mtl.mm L97-L107][imp-ctx-mtl-caps],
  [canvas.cc L2175-L2195][imp-advblend]. Where framebuffer fetch exists, an
  advanced blend reads the destination in the fragment shader without ending the
  pass. Porter-Duff modes use the fixed-function blender; multiply, screen,
  overlay and the other advanced modes compute the result in the fragment shader
  [blending.md][imp-blending].
- Opaque draws are switched to blend mode `kSrc` and write depth, which lets the
  renderer draw them in any order [canvas.cc L2489-L2492][imp-opaque],
  [color_source_contents.h L205-L208][imp-csc].
- Uniforms and vertices for one frame go into a host buffer of device
  allocations that is reset every frame. The `Context` interface hands out an
  allocator, a shader library, a sampler library, a pipeline library and command
  buffers, and Metal, Vulkan and OpenGL ES each implement it
  [host_buffer.h L22-L35][imp-hostbuffer], [context.h L71-L191][imp-context].

### Rendering on the processor

Impeller has no software backend. The FAQ says software rendering can be had by
running its Vulkan or OpenGL backend on SwiftShader or LLVMPipe
[faq L280-L282][imp-faq-software]. The standalone SDK says the same and adds
"Impeller will likely never have a dedicated software renderer" [interop README L20][imp-interop].
Flutter's shell stops with "Software rendering is incompatible with Impeller" when both are requested, and a
test checks for that message [shell.cc L527-L528][imp-shell], [shell_unittests.cc L4620-L4635][imp-shell-test].
On the CPU, Impeller only produces geometry, glyph bitmaps and a sorted list of draws.

## Text and layout

Impeller does not lay out or shape text. Flutter's text layout is done by
SkParagraph, which is part of Skia, and Impeller "does render shaped glyph runs"
[README L88-L92][imp-readme-typographer], [faq L55-L62][imp-faq-skia].

- Flutter hands Impeller an `SkTextBlob`. Impeller copies each run into a
  `TextFrame` of glyph IDs and positions and keeps a callback that returns the
  blob's outline as a path [text_frame_skia.cc L45-L101][imp-text-frame].
- Glyphs are drawn on the CPU by Skia into an 8-bit atlas, or an RGBA atlas for
  color glyphs, with subpixel positioning and slight hinting
  [typographer_context_skia.cc L278-L322][imp-glyph-raster]. The atlas is 4096
  pixels wide and grows in height from 1024 until the new glyphs fit
  [typographer_context_skia.cc L216-L257][imp-glyph-raster].
- A first pass over the display list collects every text frame before drawing, so
  the atlas is built once per frame [dl_dispatcher.cc L1166-L1197][imp-dl-firstpass],
  [lazy_glyph_atlas.cc L34-L76][imp-lazy-atlas].
- A text frame is one indexed triangle list. Glyphs missing from the atlas are
  skipped. Sampling is nearest for translation and scale, linear for rotation or
  anisotropic scale, and a contrast factor corrects for blending in linear space
  [text_contents.cc L206-L215][imp-text-contents], [text_contents.cc L309-L408][imp-text-contents],
  [glyph_atlas.frag L25-L51][imp-glyph-frag].
- Text whose scaled size exceeds 250 pixels is drawn as a path, not from the atlas
  [canvas.cc L2286-L2314][imp-text-path].

## Element tree

This section does not apply. Impeller has no element tree. Flutter's compositor
records a display list, and a dispatcher that implements Flutter's
`DlOpReceiver` turns each operation into a `Canvas` call and then into `Entity`
objects, each a transform, a blend mode, a clip depth and a `Contents`
[README L40-L43][imp-readme-flow], [dl_dispatcher.cc L302-L341][imp-dl-dispatcher],
[entity.h L20-L26][imp-entity]. The directory holds no keys, no identity and no accessibility tree.

## Input

This section does not apply. A search of `impeller` for pointer, mouse and hit
test names in `.cc`, `.h` and `.mm` files, leaving out tests and the playground,
found no match. Input reaches Flutter's framework, which rebuilds the display
list.

## Headless rendering

Impeller has no headless mode of its own: it prints no tree and replays no
input. Its golden test program renders on macOS with the Metal backend, writes
PNG files, and can report or fail on shaders that were created but never drawn
[golden_tests/README.md L1-L58][imp-golden]. The playground opens a window for
interactive checks and pixel tests [playground/README.md][imp-playground], and any
`Contents` can be rendered into an offscreen texture as a `Snapshot` [contents.cc L56-L116][imp-render-snapshot].

## Phones, embedded devices and no_std

| Need | What provides it | Source |
| --- | --- | --- |
| A GPU API library | Metal on Apple systems; a Vulkan loader reached through `vkGetInstanceProcAddr`; EGL and `eglGetProcAddress` for OpenGL ES | [context_mtl.mm L275-L277][imp-ctx-mtl-device], [context_vk.h L99-L101][imp-ctxvk-settings], [egl.cc L14][imp-egl] |
| A driver and a compositor | A `CAMetalDrawable` to present on Apple systems; a Vulkan device with the features the backend asks for; an EGL surface | [surface_mtl.mm L29-L38][imp-surface-mtl], [standalone_gles.md][imp-standalone] |
| An operating system | Threads for the task runners and for the Vulkan worker pool, fence waiter and resource manager; a writable directory for the Vulkan pipeline cache; `dispatch` on Apple systems | [vulkan_threading.md][imp-vkthreading], [context_vk.h L102][imp-ctxvk-settings], [context_mtl.mm L245-L253][imp-ctx-mtl-lib] |
| Fonts and ICU data | SkParagraph and ICU tables for text layout, about 2.5 MB in the standalone SDK | [interop README L15-L16][imp-interop] |

Nothing in Impeller is written for a freestanding target. It is C++ built with
GN and depends on Flutter's `fml` base library, Abseil, Skia for text and image
decoding, and `libtess2` [README L36-L45][imp-readme-flow], [tessellator_libtess.cc L8][imp-libtess].
The `geometry` and `tessellator` directories may not depend on the rest of
Flutter, but their `#include` lines show the C++ standard library (`<vector>`,
`<memory>`, `<cmath>`, `<sstream>`), `fml` logging and the display list's path
types. Their math and polyline generation could be ported to `no_std` with
`alloc`; the renderer, the typographer and every backend could not. Pixels are
never produced without a GPU.

## What Inuit should borrow

- Compile shaders when Inuit is built, embed the blobs and bind them to
  generated Rust structs, build every pipeline at startup from a small options
  struct, and use specialization constants instead of extra shader files, so no
  frame compiles a shader [README L120-L149][imp-readme-pipeline],
  [content_context.h L31-L108][imp-cc-options], [specialization_constants.md][imp-spec].
- Flatten curves on the CPU with Wang's formula and a tolerance from the current
  transform, and feed the same triangle strips to the software rasterizer and to
  the GPU [wangs_formula.h L12-L24][imp-wang], [fill_path_geometry.cc L41-L59][imp-fillpath].
- Draw a stroke as one triangle strip with a flag that asks the backend to
  prevent overdraw, by depth on a GPU and by a coverage check on the CPU
  [stroke_path_geometry.cc L55-L112][imp-stroke].
- Apply alpha-only opacity to each draw instead of opening an offscreen layer
  [canvas.cc L1868-L1874][imp-canvas-savelayer].
- Rasterize glyphs on the CPU into an A8 atlas, draw one text frame with one
  draw, and draw very large text as a path [typographer_context_skia.cc L278-L322][imp-glyph-raster],
  [canvas.cc L2286-L2314][imp-text-path].
- Ask each backend for a small set of capabilities, such as triangle fans,
  primitive restart, framebuffer fetch and readable multisample resolve, and
  choose the drawing path from them [fill_path_geometry.cc L41-L50][imp-fillpath],
  [canvas.cc L2175-L2195][imp-advblend].

## What Inuit should avoid

- Having no software rasterizer. Inuit must run in a guest with no GPU, and
  Impeller's own documentation calls software rendering through SwiftShader
  inadequate for interactive use [interop README L20][imp-interop].
- Depending on Skia for text layout and image decoding. SkParagraph with its ICU
  tables adds about 2.5 MB and needs an operating system for fonts
  [interop README L15-L16][imp-interop].
- A C++ code base of this size, 118,569 lines without tests in one directory.
- Requiring multisampling for every draw. It is a cost on every GPU and it has no
  place in a software path [docs.flutter.dev/perf/antialiasing][docs-antialiasing].
- Ending a render pass and copying the backdrop for every advanced blend on
  devices without framebuffer fetch [blending.md][imp-blending].

## Not verified

- The count of pipeline state objects created at startup, and whether tessellated
  path vertices are reused between frames. I did not run the engine or read the
  frame cache code.
- The FAQ's figures of 100 KB of binary size and fewer than 50 shaders. The build
  file lists 64 shader source files, and I measured neither binary.
- The Android, Linux and Windows backends were read in source only.

## Sources

All GitHub links are pinned to `9f07eecb23365e639c97ba0555312f8e4647d3fe`. Web pages
were read on 2026-12-21. The source was read from a shallow, blobless, sparse
clone of `engine/src/flutter/impeller`, `engine/src/flutter/shell/common`,
`engine/src/flutter/vulkan` and `docs/engine`, 24 MB in total.

[imp-readme]: https://github.com/flutter/flutter/blob/9f07eecb23365e639c97ba0555312f8e4647d3fe/engine/src/flutter/impeller/README.md
[imp-readme-flow]: https://github.com/flutter/flutter/blob/9f07eecb23365e639c97ba0555312f8e4647d3fe/engine/src/flutter/impeller/README.md#L36-L53
[imp-readme-typographer]: https://github.com/flutter/flutter/blob/9f07eecb23365e639c97ba0555312f8e4647d3fe/engine/src/flutter/impeller/README.md#L88-L92
[imp-readme-pipeline]: https://github.com/flutter/flutter/blob/9f07eecb23365e639c97ba0555312f8e4647d3fe/engine/src/flutter/impeller/README.md#L120-L163
[imp-readme-matrix]: https://github.com/flutter/flutter/blob/9f07eecb23365e639c97ba0555312f8e4647d3fe/engine/src/flutter/impeller/README.md#L174-L217
[imp-license]: https://github.com/flutter/flutter/blob/9f07eecb23365e639c97ba0555312f8e4647d3fe/LICENSE
[imp-patent]: https://github.com/flutter/flutter/blob/9f07eecb23365e639c97ba0555312f8e4647d3fe/PATENT_GRANT
[docs-impeller]: https://docs.flutter.dev/perf/impeller
[docs-antialiasing]: https://docs.flutter.dev/perf/antialiasing.md
[imp-faq-why]: https://github.com/flutter/flutter/blob/9f07eecb23365e639c97ba0555312f8e4647d3fe/docs/engine/impeller/docs/faq.md#L138-L230
[imp-faq-100kb]: https://github.com/flutter/flutter/blob/9f07eecb23365e639c97ba0555312f8e4647d3fe/docs/engine/impeller/docs/faq.md#L122
[imp-faq-shaders]: https://github.com/flutter/flutter/blob/9f07eecb23365e639c97ba0555312f8e4647d3fe/docs/engine/impeller/docs/faq.md#L260
[imp-faq-software]: https://github.com/flutter/flutter/blob/9f07eecb23365e639c97ba0555312f8e4647d3fe/docs/engine/impeller/docs/faq.md#L280-L282
[imp-faq-skia]: https://github.com/flutter/flutter/blob/9f07eecb23365e639c97ba0555312f8e4647d3fe/docs/engine/impeller/docs/faq.md#L55-L62
[imp-build-entity]: https://github.com/flutter/flutter/blob/9f07eecb23365e639c97ba0555312f8e4647d3fe/engine/src/flutter/impeller/entity/BUILD.gn#L7-L116
[imp-gni-mtl]: https://github.com/flutter/flutter/blob/9f07eecb23365e639c97ba0555312f8e4647d3fe/engine/src/flutter/impeller/tools/shaders_mtl.gni#L31-L79
[imp-gni-embed]: https://github.com/flutter/flutter/blob/9f07eecb23365e639c97ba0555312f8e4647d3fe/engine/src/flutter/impeller/tools/embed_blob.gni#L14-L35
[imp-spec]: https://github.com/flutter/flutter/blob/9f07eecb23365e639c97ba0555312f8e4647d3fe/docs/engine/impeller/docs/specialization_constants.md
[imp-cc-options]: https://github.com/flutter/flutter/blob/9f07eecb23365e639c97ba0555312f8e4647d3fe/engine/src/flutter/impeller/entity/contents/content_context.h#L31-L108
[imp-cc-default]: https://github.com/flutter/flutter/blob/9f07eecb23365e639c97ba0555312f8e4647d3fe/engine/src/flutter/impeller/entity/contents/content_context.cc#L539-L616
[imp-ctx-mtl-lib]: https://github.com/flutter/flutter/blob/9f07eecb23365e639c97ba0555312f8e4647d3fe/engine/src/flutter/impeller/renderer/backend/metal/context_mtl.mm#L232-L273
[imp-ctx-mtl-device]: https://github.com/flutter/flutter/blob/9f07eecb23365e639c97ba0555312f8e4647d3fe/engine/src/flutter/impeller/renderer/backend/metal/context_mtl.mm#L275-L287
[imp-ctx-mtl-caps]: https://github.com/flutter/flutter/blob/9f07eecb23365e639c97ba0555312f8e4647d3fe/engine/src/flutter/impeller/renderer/backend/metal/context_mtl.mm#L97-L107
[imp-shaderlib-vk]: https://github.com/flutter/flutter/blob/9f07eecb23365e639c97ba0555312f8e4647d3fe/engine/src/flutter/impeller/renderer/backend/vulkan/shader_library_vk.cc#L69-L77
[imp-shaderlib-gles]: https://github.com/flutter/flutter/blob/9f07eecb23365e639c97ba0555312f8e4647d3fe/engine/src/flutter/impeller/renderer/backend/gles/shader_library_gles.cc#L69-L77
[imp-pipeline-gles]: https://github.com/flutter/flutter/blob/9f07eecb23365e639c97ba0555312f8e4647d3fe/engine/src/flutter/impeller/renderer/backend/gles/pipeline_library_gles.cc#L117-L189
[imp-ctxvk-settings]: https://github.com/flutter/flutter/blob/9f07eecb23365e639c97ba0555312f8e4647d3fe/engine/src/flutter/impeller/renderer/backend/vulkan/context_vk.h#L99-L120
[imp-surface-mtl]: https://github.com/flutter/flutter/blob/9f07eecb23365e639c97ba0555312f8e4647d3fe/engine/src/flutter/impeller/renderer/backend/metal/surface_mtl.mm#L29-L38
[imp-vkthreading]: https://github.com/flutter/flutter/blob/9f07eecb23365e639c97ba0555312f8e4647d3fe/docs/engine/impeller/docs/vulkan_threading.md
[imp-egl]: https://github.com/flutter/flutter/blob/9f07eecb23365e639c97ba0555312f8e4647d3fe/engine/src/flutter/impeller/toolkit/egl/egl.cc#L14
[imp-android-proctable]: https://github.com/flutter/flutter/blob/9f07eecb23365e639c97ba0555312f8e4647d3fe/engine/src/flutter/impeller/toolkit/android/proc_table.cc#L35-L36
[imp-standalone]: https://github.com/flutter/flutter/blob/9f07eecb23365e639c97ba0555312f8e4647d3fe/docs/engine/impeller/docs/standalone_gles.md
[imp-android]: https://github.com/flutter/flutter/blob/9f07eecb23365e639c97ba0555312f8e4647d3fe/docs/engine/impeller/docs/android.md
[imp-fillpath]: https://github.com/flutter/flutter/blob/9f07eecb23365e639c97ba0555312f8e4647d3fe/engine/src/flutter/impeller/entity/geometry/fill_path_geometry.cc#L41-L76
[imp-wang]: https://github.com/flutter/flutter/blob/9f07eecb23365e639c97ba0555312f8e4647d3fe/engine/src/flutter/impeller/geometry/wangs_formula.h#L12-L48
[imp-libtess]: https://github.com/flutter/flutter/blob/9f07eecb23365e639c97ba0555312f8e4647d3fe/engine/src/flutter/impeller/tessellator/tessellator_libtess.cc#L85-L136
[imp-libtess-c]: https://github.com/flutter/flutter/blob/9f07eecb23365e639c97ba0555312f8e4647d3fe/engine/src/flutter/impeller/tessellator/c/tessellator.cc#L48
[imp-csc]: https://github.com/flutter/flutter/blob/9f07eecb23365e639c97ba0555312f8e4647d3fe/engine/src/flutter/impeller/entity/contents/color_source_contents.h#L121-L220
[imp-circle]: https://github.com/flutter/flutter/blob/9f07eecb23365e639c97ba0555312f8e4647d3fe/engine/src/flutter/impeller/entity/contents/circle_contents.cc#L40-L68
[imp-circle-frag]: https://github.com/flutter/flutter/blob/9f07eecb23365e639c97ba0555312f8e4647d3fe/engine/src/flutter/impeller/entity/shaders/circle.frag#L24-L49
[imp-stroke]: https://github.com/flutter/flutter/blob/9f07eecb23365e639c97ba0555312f8e4647d3fe/engine/src/flutter/impeller/entity/geometry/stroke_path_geometry.cc#L55-L112
[imp-canvas-savelayer]: https://github.com/flutter/flutter/blob/9f07eecb23365e639c97ba0555312f8e4647d3fe/engine/src/flutter/impeller/display_list/canvas.cc#L1850-L2095
[imp-paint-peephole]: https://github.com/flutter/flutter/blob/9f07eecb23365e639c97ba0555312f8e4647d3fe/engine/src/flutter/impeller/display_list/paint.h#L37-L44
[imp-opacity]: https://github.com/flutter/flutter/blob/9f07eecb23365e639c97ba0555312f8e4647d3fe/engine/src/flutter/impeller/entity/contents/color_source_contents.cc#L20-L44
[imp-inline]: https://github.com/flutter/flutter/blob/9f07eecb23365e639c97ba0555312f8e4647d3fe/engine/src/flutter/impeller/entity/inline_pass_context.cc#L78-L152
[imp-flip]: https://github.com/flutter/flutter/blob/9f07eecb23365e639c97ba0555312f8e4647d3fe/engine/src/flutter/impeller/entity/entity_pass_target.cc#L20-L69
[imp-advblend]: https://github.com/flutter/flutter/blob/9f07eecb23365e639c97ba0555312f8e4647d3fe/engine/src/flutter/impeller/display_list/canvas.cc#L2175-L2195
[imp-opaque]: https://github.com/flutter/flutter/blob/9f07eecb23365e639c97ba0555312f8e4647d3fe/engine/src/flutter/impeller/display_list/canvas.cc#L2489-L2492
[imp-blending]: https://github.com/flutter/flutter/blob/9f07eecb23365e639c97ba0555312f8e4647d3fe/docs/engine/impeller/docs/blending.md
[imp-hostbuffer]: https://github.com/flutter/flutter/blob/9f07eecb23365e639c97ba0555312f8e4647d3fe/engine/src/flutter/impeller/core/host_buffer.h#L22-L35
[imp-context]: https://github.com/flutter/flutter/blob/9f07eecb23365e639c97ba0555312f8e4647d3fe/engine/src/flutter/impeller/renderer/context.h#L71-L191
[imp-interop]: https://github.com/flutter/flutter/blob/9f07eecb23365e639c97ba0555312f8e4647d3fe/engine/src/flutter/impeller/toolkit/interop/README.md#L15-L20
[imp-shell]: https://github.com/flutter/flutter/blob/9f07eecb23365e639c97ba0555312f8e4647d3fe/engine/src/flutter/shell/common/shell.cc#L527-L528
[imp-shell-test]: https://github.com/flutter/flutter/blob/9f07eecb23365e639c97ba0555312f8e4647d3fe/engine/src/flutter/shell/common/shell_unittests.cc#L4620-L4635
[imp-text-frame]: https://github.com/flutter/flutter/blob/9f07eecb23365e639c97ba0555312f8e4647d3fe/engine/src/flutter/impeller/typographer/backends/skia/text_frame_skia.cc#L45-L101
[imp-glyph-raster]: https://github.com/flutter/flutter/blob/9f07eecb23365e639c97ba0555312f8e4647d3fe/engine/src/flutter/impeller/typographer/backends/skia/typographer_context_skia.cc#L216-L322
[imp-lazy-atlas]: https://github.com/flutter/flutter/blob/9f07eecb23365e639c97ba0555312f8e4647d3fe/engine/src/flutter/impeller/typographer/lazy_glyph_atlas.cc#L34-L76
[imp-text-contents]: https://github.com/flutter/flutter/blob/9f07eecb23365e639c97ba0555312f8e4647d3fe/engine/src/flutter/impeller/entity/contents/text_contents.cc#L206-L408
[imp-glyph-frag]: https://github.com/flutter/flutter/blob/9f07eecb23365e639c97ba0555312f8e4647d3fe/engine/src/flutter/impeller/entity/shaders/glyph_atlas.frag#L25-L51
[imp-text-path]: https://github.com/flutter/flutter/blob/9f07eecb23365e639c97ba0555312f8e4647d3fe/engine/src/flutter/impeller/display_list/canvas.cc#L2286-L2314
[imp-dl-dispatcher]: https://github.com/flutter/flutter/blob/9f07eecb23365e639c97ba0555312f8e4647d3fe/engine/src/flutter/impeller/display_list/dl_dispatcher.cc#L302-L341
[imp-dl-firstpass]: https://github.com/flutter/flutter/blob/9f07eecb23365e639c97ba0555312f8e4647d3fe/engine/src/flutter/impeller/display_list/dl_dispatcher.cc#L1166-L1197
[imp-entity]: https://github.com/flutter/flutter/blob/9f07eecb23365e639c97ba0555312f8e4647d3fe/engine/src/flutter/impeller/entity/entity.h#L20-L26
[imp-render-snapshot]: https://github.com/flutter/flutter/blob/9f07eecb23365e639c97ba0555312f8e4647d3fe/engine/src/flutter/impeller/entity/contents/contents.cc#L56-L116
[imp-golden]: https://github.com/flutter/flutter/blob/9f07eecb23365e639c97ba0555312f8e4647d3fe/engine/src/flutter/impeller/golden_tests/README.md
[imp-playground]: https://github.com/flutter/flutter/blob/9f07eecb23365e639c97ba0555312f8e4647d3fe/engine/src/flutter/impeller/playground/README.md
