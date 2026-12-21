# Ghostty: a renderer study

Ghostty is a terminal emulator written in Zig by Mitchell Hashimoto and contributors. It draws a grid
of cells with Metal on Apple systems and OpenGL elsewhere, and it can also be built as an embedded
library ([`README.md` L7-L10](https://github.com/ghostty-org/ghostty/blob/5123a918e0fcac363bbeeb8fbb906a72eaa7a6d8/README.md#L7-L10),
[`README.md` L24-L27](https://github.com/ghostty-org/ghostty/blob/5123a918e0fcac363bbeeb8fbb906a72eaa7a6d8/README.md#L24-L27)).
This study reads how it puts text on a graphics processor, how it keeps a key press close to the
next frame, and what it needs from an operating system.

## Facts

| Item | Value | Source |
| --- | --- | --- |
| Repository | `https://github.com/ghostty-org/ghostty`, default branch `main` | Clone under `/tmp` |
| Revision read | `5123a918e0fcac363bbeeb8fbb906a72eaa7a6d8`, committed 2026-12-20T23:19:16-06:00 | `git log -1 --format=%cI` in the clone |
| License | MIT. `LICENSE` begins "MIT License" and "Copyright (c) 2024 Mitchell Hashimoto, Ghostty contributors" | [`LICENSE` L1-L3](https://github.com/ghostty-org/ghostty/blob/5123a918e0fcac363bbeeb8fbb906a72eaa7a6d8/LICENSE#L1-L3) |
| Latest version | Tag `v1.4.0`, whose commit `83fb95624b0439ee660c2679b43b38c8b63769cd` is dated 2026-10-27 and titled "Bump version to 1.4.0" | `git ls-remote --tags`, `git log -1 v1.4.0` |
| Language required | Zig 0.17.0 or a later 0.17.x. No Rust | [`build.zig.zon` L7](https://github.com/ghostty-org/ghostty/blob/5123a918e0fcac363bbeeb8fbb906a72eaa7a6d8/build.zig.zon#L7), [`PACKAGING.md` L62-L70](https://github.com/ghostty-org/ghostty/blob/5123a918e0fcac363bbeeb8fbb906a72eaa7a6d8/PACKAGING.md#L62-L70) |
| Size | `src/renderer` has 15,863 lines of Zig, Metal and GLSL. `src/font` has 30,815, `src/config` 15,467 and `src/Surface.zig` 6,805 lines. The partial checkout is 46 MB | `find`, `wc -l`, `du -sh` in the clone |
| Graphics backends | Metal on Apple systems, OpenGL 4.3 or later through EGL on others | [`src/renderer/backend.zig` L5-L16](https://github.com/ghostty-org/ghostty/blob/5123a918e0fcac363bbeeb8fbb906a72eaa7a6d8/src/renderer/backend.zig#L5-L16), [`src/renderer/OpenGL.zig` L38-L40](https://github.com/ghostty-org/ghostty/blob/5123a918e0fcac363bbeeb8fbb906a72eaa7a6d8/src/renderer/OpenGL.zig#L38-L40) |
| Font backends | CoreText on macOS, FreeType with fontconfig on Linux, FreeType with a Windows font folder scan on Windows, the browser canvas in a web build | [`src/font/backend.zig` L3-L61](https://github.com/ghostty-org/ghostty/blob/5123a918e0fcac363bbeeb8fbb906a72eaa7a6d8/src/font/backend.zig#L3-L61) |
| Application runtimes | GTK on Linux, an embedded library, and a browser module | [`src/apprt.zig` L43-L50](https://github.com/ghostty-org/ghostty/blob/5123a918e0fcac363bbeeb8fbb906a72eaa7a6d8/src/apprt.zig#L43-L50) |

## Lessons for Inuit

Ghostty draws all of its text in one instanced call from a one-channel coverage atlas, and it keeps a
frame cheap by rebuilding only the rows that changed and by skipping a frame that would be identical
to the last one. Its renderer is one generic body written against a small graphics interface, with a
thin Metal implementation and a thin OpenGL implementation, a split Inuit could use between shared
scene code and GPU backends. None of this runs in Space: it needs a graphics
driver, threads, an event loop, a pseudo-terminal and a system font library. Inuit's CPU painter
could reproduce the same blend that Ghostty's shader performs, a premultiplied colour
multiplied by coverage, so that the two painters agree. A terminal gets one rasterization per glyph
because its cells sit on a whole-pixel grid; a proportional layout such as a `.crepus` screen does
not, so Inuit cannot copy the glyph cache key as it stands.

## Drawing

The renderer is split in three. `src/renderer/generic.zig` defines `Renderer(comptime GraphicsAPI:
type)`, 3,693 lines that hold every decision
([`generic.zig` L90](https://github.com/ghostty-org/ghostty/blob/5123a918e0fcac363bbeeb8fbb906a72eaa7a6d8/src/renderer/generic.zig#L90)).
The graphics API must provide a `Target`, a `Frame`, a `RenderPass` made of steps, a `Pipeline`, a
`Buffer`, a `Texture`, a `Sampler` and shader sources
([L51-L88](https://github.com/ghostty-org/ghostty/blob/5123a918e0fcac363bbeeb8fbb906a72eaa7a6d8/src/renderer/generic.zig#L51-L88),
[L102-L109](https://github.com/ghostty-org/ghostty/blob/5123a918e0fcac363bbeeb8fbb906a72eaa7a6d8/src/renderer/generic.zig#L102-L109)).
`src/renderer/Metal.zig` and `src/renderer/metal/` implement it for Metal, and
`src/renderer/OpenGL.zig` and `src/renderer/opengl/` implement it for OpenGL. The shader sources
are written twice, as Metal Shading Language in `shaders.metal` and as GLSL in `shaders/glsl/`
([`src/renderer/metal/shaders.zig` L13-L46](https://github.com/ghostty-org/ghostty/blob/5123a918e0fcac363bbeeb8fbb906a72eaa7a6d8/src/renderer/metal/shaders.zig#L13-L46),
[`src/renderer/opengl/shaders.zig` L10-L43](https://github.com/ghostty-org/ghostty/blob/5123a918e0fcac363bbeeb8fbb906a72eaa7a6d8/src/renderer/opengl/shaders.zig#L10-L43)).

One frame is one render pass with these steps in order
([`generic.zig` L1911-L2010](https://github.com/ghostty-org/ghostty/blob/5123a918e0fcac363bbeeb8fbb906a72eaa7a6d8/src/renderer/generic.zig#L1911-L2010)):
a background colour drawn as one triangle that covers the screen, or a background image; images that
sit behind the text; the cell backgrounds, again one triangle that covers the screen and reads one
four-byte colour per cell from a buffer
([L1959-L1965](https://github.com/ghostty-org/ghostty/blob/5123a918e0fcac363bbeeb8fbb906a72eaa7a6d8/src/renderer/generic.zig#L1959-L1965));
then the text, one instanced draw of a four-vertex triangle strip per glyph, with the two atlas
textures bound ([L1975-L1992](https://github.com/ghostty-org/ghostty/blob/5123a918e0fcac363bbeeb8fbb906a72eaa7a6d8/src/renderer/generic.zig#L1975-L1992));
then images in front of the text. Custom shaders, if any, run afterwards as full-screen passes that
ping-pong between two textures ([L2012-L2040](https://github.com/ghostty-org/ghostty/blob/5123a918e0fcac363bbeeb8fbb906a72eaa7a6d8/src/renderer/generic.zig#L2012-L2040)).

One text instance is a `CellText` of 32 bytes: the glyph's position and size in the atlas, its
bearings, its grid position, its colour, which atlas to sample and two flags
([`src/renderer/metal/shaders.zig` L267-L290](https://github.com/ghostty-org/ghostty/blob/5123a918e0fcac363bbeeb8fbb906a72eaa7a6d8/src/renderer/metal/shaders.zig#L267-L290)).
The vertex shader turns it into a quad at the cell position plus the bearings, and takes the colour
of the cell behind it from the background buffer
([`shaders.metal` L556-L676](https://github.com/ghostty-org/ghostty/blob/5123a918e0fcac363bbeeb8fbb906a72eaa7a6d8/src/renderer/shaders/shaders.metal#L556-L676)).

Each frame has its own GPU state: a uniform buffer, the two cell buffers, a copy of each atlas
texture, an off-screen target and a background-image buffer. Three copies exist, and a semaphore
hands out one at a time, so the processor can fill the next frame while the GPU still draws the last
one ([`generic.zig` L302-L354](https://github.com/ghostty-org/ghostty/blob/5123a918e0fcac363bbeeb8fbb906a72eaa7a6d8/src/renderer/generic.zig#L302-L354),
[L365-L484](https://github.com/ghostty-org/ghostty/blob/5123a918e0fcac363bbeeb8fbb906a72eaa7a6d8/src/renderer/generic.zig#L365-L484)). A frame is released when the graphics API reports it complete
([L2046-L2067](https://github.com/ghostty-org/ghostty/blob/5123a918e0fcac363bbeeb8fbb906a72eaa7a6d8/src/renderer/generic.zig#L2046-L2067)).

Metal draws into a texture backed by an IOSurface and, when the command buffer completes, presents it
by setting a layer's contents on the main thread
([`src/renderer/metal/Frame.zig` L67-L91](https://github.com/ghostty-org/ghostty/blob/5123a918e0fcac363bbeeb8fbb906a72eaa7a6d8/src/renderer/metal/Frame.zig#L67-L91),
[L108-L131](https://github.com/ghostty-org/ghostty/blob/5123a918e0fcac363bbeeb8fbb906a72eaa7a6d8/src/renderer/metal/Frame.zig#L108-L131),
[`src/renderer/metal/IOSurfaceLayer.zig` L50-L53](https://github.com/ghostty-org/ghostty/blob/5123a918e0fcac363bbeeb8fbb906a72eaa7a6d8/src/renderer/metal/IOSurfaceLayer.zig#L50-L53)).
The atlas textures are uploaded to a frame only when the atlas's change counter has moved
([`generic.zig` L1889-L1905](https://github.com/ghostty-org/ghostty/blob/5123a918e0fcac363bbeeb8fbb906a72eaa7a6d8/src/renderer/generic.zig#L1889-L1905)).

What needs what: the Metal backend compiles only for macOS and iOS and needs a view, a Metal device
and IOSurface ([`src/renderer/Metal.zig` L56-L64](https://github.com/ghostty-org/ghostty/blob/5123a918e0fcac363bbeeb8fbb906a72eaa7a6d8/src/renderer/Metal.zig#L56-L64)).
The OpenGL backend needs EGL and OpenGL 4.3
([`src/renderer/OpenGL.zig` L52-L72](https://github.com/ghostty-org/ghostty/blob/5123a918e0fcac363bbeeb8fbb906a72eaa7a6d8/src/renderer/OpenGL.zig#L52-L72)).
Both need a graphics driver and an operating system. A program calls EGL or Metal directly, but
neither exists without the driver beneath it. On macOS the finished frame is handed to a Core
Animation layer ([`src/renderer/metal/IOSurfaceLayer.zig` L1-L2](https://github.com/ghostty-org/ghostty/blob/5123a918e0fcac363bbeeb8fbb906a72eaa7a6d8/src/renderer/metal/IOSurfaceLayer.zig#L1-L2)),
so that the window compositor shows it; I did not read the code on that side.

## Text and layout

Glyphs go into two square texture atlases, one gray with one byte per pixel for text and one with
four bytes per pixel for emoji. Both start at 512 pixels on a side
([`src/font/SharedGrid.zig` L104-L106](https://github.com/ghostty-org/ghostty/blob/5123a918e0fcac363bbeeb8fbb906a72eaa7a6d8/src/font/SharedGrid.zig#L104-L106)).
Rectangles are packed into a list of free nodes by a method that the file traces to a paper by Jukka
Jylänki and to freetype-gl ([`src/font/Atlas.zig` L1-L14](https://github.com/ghostty-org/ghostty/blob/5123a918e0fcac363bbeeb8fbb906a72eaa7a6d8/src/font/Atlas.zig#L1-L14),
[L136-L210](https://github.com/ghostty-org/ghostty/blob/5123a918e0fcac363bbeeb8fbb906a72eaa7a6d8/src/font/Atlas.zig#L136-L210)).
When a glyph does not fit, the atlas doubles its side and the glyph is drawn again. I found no
eviction ([`SharedGrid.zig` L483-L493](https://github.com/ghostty-org/ghostty/blob/5123a918e0fcac363bbeeb8fbb906a72eaa7a6d8/src/font/SharedGrid.zig#L483-L493)).

On macOS, CoreText draws each glyph into an alpha-only bitmap context. The fractional part of the
glyph's position is added as a translation before drawing, so each glyph is rasterized at its own
subpixel position. Subpixel positioning is on, subpixel quantization is off, antialiasing is on, and
an optional smoothing can thicken the stroke
([`src/font/face/coretext.zig` L403-L407](https://github.com/ghostty-org/ghostty/blob/5123a918e0fcac363bbeeb8fbb906a72eaa7a6d8/src/font/face/coretext.zig#L403-L407),
[L478-L498](https://github.com/ghostty-org/ghostty/blob/5123a918e0fcac363bbeeb8fbb906a72eaa7a6d8/src/font/face/coretext.zig#L478-L498),
[L522-L526](https://github.com/ghostty-org/ghostty/blob/5123a918e0fcac363bbeeb8fbb906a72eaa7a6d8/src/font/face/coretext.zig#L522-L526)).
Emoji are drawn in Display P3 with premultiplied alpha
([L426-L432](https://github.com/ghostty-org/ghostty/blob/5123a918e0fcac363bbeeb8fbb906a72eaa7a6d8/src/font/face/coretext.zig#L426-L432)).
With FreeType, glyphs are loaded with flags that the user can set, with normal, light or monochrome
hinting ([`src/font/face/freetype.zig` L356-L394](https://github.com/ghostty-org/ghostty/blob/5123a918e0fcac363bbeeb8fbb906a72eaa7a6d8/src/font/face/freetype.zig#L356-L394)).

The fragment shader samples the gray atlas with a nearest-neighbour sampler in pixel coordinates, so
one atlas texel lands on exactly one screen pixel and nothing is filtered
([`shaders.metal` L678-L708](https://github.com/ghostty-org/ghostty/blob/5123a918e0fcac363bbeeb8fbb906a72eaa7a6d8/src/renderer/shaders/shaders.metal#L678-L708)).
It then multiplies the premultiplied text colour by that coverage
([L734-L739](https://github.com/ghostty-org/ghostty/blob/5123a918e0fcac363bbeeb8fbb906a72eaa7a6d8/src/renderer/shaders/shaders.metal#L734-L739)).
The `alpha-blending` setting chooses between `native`, `linear` and `linear-corrected`. On macOS the
default is `native`, elsewhere `linear-corrected`
([`src/config/Config.zig` L384-L412](https://github.com/ghostty-org/ghostty/blob/5123a918e0fcac363bbeeb8fbb906a72eaa7a6d8/src/config/Config.zig#L384-L412)).
In linear mode the shader first linearizes the colour, and in corrected mode it also rescales the
coverage so that a blend in linear light looks like the usual blend
([`shaders.metal` L710-L732](https://github.com/ghostty-org/ghostty/blob/5123a918e0fcac363bbeeb8fbb906a72eaa7a6d8/src/renderer/shaders/shaders.metal#L710-L732)).

A glyph is rasterized when first needed and cached under a 64-bit key made of the glyph index, the
face index, the cell width, the thickening flag and the constraint width
([`SharedGrid.zig` L539-L580](https://github.com/ghostty-org/ghostty/blob/5123a918e0fcac363bbeeb8fbb906a72eaa7a6d8/src/font/SharedGrid.zig#L539-L580)).
The subpixel position is not part of the key. Cells are a whole number of pixels wide and high
([`src/font/Metrics.zig` L7-L8](https://github.com/ghostty-org/ghostty/blob/5123a918e0fcac363bbeeb8fbb906a72eaa7a6d8/src/font/Metrics.zig#L7-L8)),
so every glyph of a font lands at the same place inside its cell.

Before rendering, each row of cells is shaped. A run iterator splits the row where the style or the
font changes, HarfBuzz shapes runs where FreeType is used, CoreText shapes them on macOS, and the
result is a list of glyph indices with offsets
([`src/font/shape.zig` L19-L58](https://github.com/ghostty-org/ghostty/blob/5123a918e0fcac363bbeeb8fbb906a72eaa7a6d8/src/font/shape.zig#L19-L58)).
Shaped runs are cached under a 64-bit hash in a table of 256 buckets; the file says shaping was once
96 percent of frame time on the author's machine
([`src/font/shaper/Cache.zig` L1-L45](https://github.com/ghostty-org/ghostty/blob/5123a918e0fcac363bbeeb8fbb906a72eaa7a6d8/src/font/shaper/Cache.zig#L1-L45)).

## Element tree

Ghostty has no element tree. It has terminal cells, kept in a paged list with one dirty flag per
row. The renderer copies what it needs under the terminal lock, then rebuilds only the rows whose
flag is set and clears the flag
([`generic.zig` L2630-L2758](https://github.com/ghostty-org/ghostty/blob/5123a918e0fcac363bbeeb8fbb906a72eaa7a6d8/src/renderer/generic.zig#L2630-L2758)).
The per-row glyph lists are kept between frames and joined into one buffer for each frame.

## Input

A key press reaches `Surface.keyCallback`. A key binding is tried first; otherwise the key is
encoded and written to the pseudo-terminal
([`src/Surface.zig` L2830-L2878](https://github.com/ghostty-org/ghostty/blob/5123a918e0fcac363bbeeb8fbb906a72eaa7a6d8/src/Surface.zig#L2830-L2878),
[L2977-L2990](https://github.com/ghostty-org/ghostty/blob/5123a918e0fcac363bbeeb8fbb906a72eaa7a6d8/src/Surface.zig#L2977-L2990)).
A write alone causes no redraw. The program's reply comes back through the input thread, which wakes
the renderer once after it has handled all its messages
([`src/termio/Thread.zig` L307-L314](https://github.com/ghostty-org/ghostty/blob/5123a918e0fcac363bbeeb8fbb906a72eaa7a6d8/src/termio/Thread.zig#L307-L314),
[L374-L378](https://github.com/ghostty-org/ghostty/blob/5123a918e0fcac363bbeeb8fbb906a72eaa7a6d8/src/termio/Thread.zig#L374-L378)).

The renderer runs on its own thread with an event loop. When it is woken, it drains its mailbox and
draws at once. Code that would wait ten milliseconds to merge redraws is present but commented out
([`src/renderer/Thread.zig` L474-L516](https://github.com/ghostty-org/ghostty/blob/5123a918e0fcac363bbeeb8fbb906a72eaa7a6d8/src/renderer/Thread.zig#L474-L516)).
On macOS the thread runs at the user-interactive quality of service while its window is visible and
focused ([L259-L287](https://github.com/ghostty-org/ghostty/blob/5123a918e0fcac363bbeeb8fbb906a72eaa7a6d8/src/renderer/Thread.zig#L259-L287)).
A frame that would equal the last one is not drawn
([`generic.zig` L1794-L1807](https://github.com/ghostty-org/ghostty/blob/5123a918e0fcac363bbeeb8fbb906a72eaa7a6d8/src/renderer/generic.zig#L1794-L1807)).
While cells change, a display link paces frames to the screen, and the thread then draws only when
the link wakes it ([L1186-L1190](https://github.com/ghostty-org/ghostty/blob/5123a918e0fcac363bbeeb8fbb906a72eaa7a6d8/src/renderer/generic.zig#L1186-L1190),
[L1303-L1311](https://github.com/ghostty-org/ghostty/blob/5123a918e0fcac363bbeeb8fbb906a72eaa7a6d8/src/renderer/generic.zig#L1303-L1311)).
Mouse hover and link highlighting use the boxes of the current grid.

## Headless rendering

I found no way to render a frame to an image. The command-line actions list fonts, themes, colours,
key bindings and actions, show and validate the configuration, and show which face draws a
codepoint (`git ls-tree HEAD src/cli/`). A surface can hand a finished frame to the runtime that
embeds it, which composites it with other interface elements
([`generic.zig` L86-L88](https://github.com/ghostty-org/ghostty/blob/5123a918e0fcac363bbeeb8fbb906a72eaa7a6d8/src/renderer/generic.zig#L86-L88)).

## Phones, embedded devices and no_std

Ghostty needs an operating system on every target. It uses the Zig standard library throughout, with
its allocators, hash maps and threads. It needs a pseudo-terminal for the shell, one thread for
input and one for rendering, an event loop, GTK or an embedding host for the window, CoreText or
FreeType with fontconfig and HarfBuzz for fonts, and a graphics driver. On macOS it also needs
IOSurface and a Core Animation layer. The only build without a full operating system is the browser
module, which uses the canvas to measure and draw glyphs
([`src/font/backend.zig` L31-L47](https://github.com/ghostty-org/ghostty/blob/5123a918e0fcac363bbeeb8fbb906a72eaa7a6d8/src/font/backend.zig#L31-L47)).
The Metal backend compiles for iOS as well as macOS and accepts a `UIView`
([`src/renderer/Metal.zig` L79-L89](https://github.com/ghostty-org/ghostty/blob/5123a918e0fcac363bbeeb8fbb906a72eaa7a6d8/src/renderer/Metal.zig#L79-L89)).
Nothing in it can be built without a standard library.

## What Inuit should borrow

1. One generic renderer written against a small graphics interface, with one thin implementation
   per API. In Rust the interface would be a trait.
2. Per-frame GPU state in several copies, handed out under a semaphore and released on completion.
3. One instanced draw for all text, with a 32-byte instance per glyph.
4. A coverage mask kept apart from colour, and the blend done in the shader with a choice of
   gamma-space or linear-light blending.
5. A render thread woken by an event that draws at once, and no frame when nothing changed.
6. Shaped runs cached under a hash of the text and the font.

## What Inuit should avoid

1. Redrawing the whole frame, with two full-screen passes and every glyph instance uploaded again,
   whenever one character changes. Inuit needs to repaint only what moved.
2. Glyph caches that depend on CoreText or FreeType. Space has neither, so Inuit needs its own
   outline rasterizer for the CPU path and for its texture uploads.
3. An atlas that only grows.
4. A glyph cache key with no subpixel position, which works only for a grid of whole pixels.
5. The Zig source, which a Rust project cannot use.

## Not verified

- I did not build or run Ghostty and measured no latency. The claims above come from reading code.
- I searched one Swift file of the macOS application for key handling and read none of the GTK
  runtime. I found no feature that delivers key events ahead of the run loop at this revision.
- I did not read the parser for the program's output or the page list that stores cells.

## Sources

All read on 2026-12-21.

- Ghostty at `5123a918e0fcac363bbeeb8fbb906a72eaa7a6d8`: `README.md`, `LICENSE`, `PACKAGING.md`,
  `build.zig.zon`, `src/apprt.zig`, `src/Surface.zig`, `src/cli/` names, `src/termio/Thread.zig`,
  parts of `src/renderer/`, `src/font/` and `src/config/Config.zig`. Cloned from
  `https://github.com/ghostty-org/ghostty`.
- Tag `v1.4.0` of the same repository, fetched to read its date.
