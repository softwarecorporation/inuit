# Renderers compared

Inuit must draw on a graphics processor and inside a guest with neither a
graphics processor nor an operating system. The first table compares renderers
and supporting libraries. The [second table](#what-changes-for-inuit) connects
design decisions to Inuit's milestones. Each row links to its sources.

| Renderer | What it is | Licence | Draws with | Draws with the processor alone | Builds without a standard library |
| --- | --- | --- | --- | --- | --- |
| [Rune](../research/rune.md) | A UI framework with its own renderer | MIT | Its own Metal backend or wgpu, from flat records of 128 bytes | Yes, a painter that mirrors the shader | Two crates; the layout crate uses the standard library in a few places |
| [Masonry](../research/masonry.md) | The widget tree of Xilem | Apache-2.0 | Vello on wgpu, from a recorded scene | Only in its test harness, through `vello_cpu` | One crate |
| [GPUI and gpui-ce](../research/gpui.md) | Zed's UI framework and a community fork | Apache-2.0 | Its own Metal and Direct3D renderers, and wgpu for Vulkan, OpenGL and WebGPU | No | No |
| [Skia](../research/skia.md) | A drawing library in C++ | BSD-3-Clause | Its raster backend for the processor and Ganesh or Graphite for the graphics processor | Yes | No |
| [Fabric](../research/fabric.md) | React Native's renderer | MIT | Nothing: it mounts platform views | Not applicable | No |
| [Halcyon](../research/halcyon.md) | A retained widget framework | MIT | wgpu, from a plan built on the processor | No | No |
| [Native UI and the Native SDK from Vercel Labs](../research/vercel-native.md) | A Zig toolkit with its own renderer | Apache-2.0 | Metal, Direct2D with a software fallback, or a processor renderer | Yes, into buffers the caller provides, without allocating | No |
| [The `ui` library of Vercel Labs](../research/vercel-ui.md) | A library of behaviours for the browser | Apache-2.0 | Nothing: it is not a renderer | Not applicable | No |
| [Core Animation](../research/core-animation.md) | Apple's compositor | Proprietary | A render server in its own process | Not applicable | No |
| [Fuchsia Flatland](../research/fuchsia-flatland.md) | Fuchsia's compositor | BSD-3-Clause | Vulkan and its own display compositor | Not applicable | No |
| [Chromium's compositor](../research/chromium-viz.md) | The compositor of Chrome | BSD-3-Clause | The graphics processor, with surfaces shown straight from a display plane | A C++ fallback (SWGL) | No |
| [The kernel's graphics interface](../research/linux-drm-compositors.md) | DRM and KMS, read through Smithay and wlroots | MIT for both compositors | Buffers shared as DMA-BUF and put on screen by KMS | Not applicable | No |
| [WebRender](../research/webrender.md) | Firefox's renderer | MPL-2.0 | OpenGL batches from cached pictures and render tasks | Yes, SWGL in C++ | No |
| [Android graphics](../research/android-graphics.md) | A phone's window and display services | Mostly Apache-2.0 for AOSP; drivers vary | Vulkan on an `ANativeWindow`, then SurfaceFlinger | A program can write pixels into a locked window buffer | No |
| [Windows graphics](../research/windows-graphics.md) | Windows drawing and composition services | Proprietary system components | Vulkan on a Win32 surface or Direct3D 12 with DXGI | WARP for Direct3D | No |
| [Embedded graphics processors](../research/embedded-gpus.md) | Board-specific rendering and display paths | LVGL is MIT; drivers vary | Vulkan display or OpenGL ES with EGL, with KMS on Linux where available | Yes, into a caller's pixel buffer | Inuit's software path can; Linux display calls need a host |
| [Vello's sparse strips](../research/vello-sparse-strips.md) | One encoding of a scene for two painters | Apache-2.0 OR MIT | A compute shader | Yes, `vello_cpu` | Yes, `vello_cpu`, `vello_common` and `glifo` with `libm` |
| [Impeller](../research/impeller.md) | Flutter's renderer | BSD-3-Clause | Metal, Vulkan and OpenGL, with shaders compiled ahead of time | No | No |
| [Rive Renderer](../research/rive-renderer.md) | A vector renderer that fills many paths in one pass | MIT | The graphics processor, with a coverage count kept for each pixel | No | No |
| [Clay](../research/clay.md) | A layout library in C | zlib/libpng | Nothing: it writes flat render commands | Not applicable | Yes |
| [Ghostty](../research/ghostty.md) | A terminal emulator in Zig | MIT | Thin Metal and OpenGL backends from a shared renderer | No | No |
| [Slug](../research/slug.md) | A text renderer for the graphics processor | Proprietary; reference shaders MIT or Apache-2.0 | Curves evaluated in the fragment shader | No | Not applicable |
| [wgpu](../research/supporting-crates-drawing.md) | A graphics abstraction in Rust | MIT OR Apache-2.0 | Metal, Vulkan, DirectX 12, OpenGL ES and WebGPU | No | Only `wgpu-types` |
| [Vello](../research/supporting-crates-drawing.md) | A vector renderer for the graphics processor | Apache-2.0 OR MIT | A compute shader | Through `vello_cpu` | The processor crates |
| [tiny-skia](../research/supporting-crates-drawing.md) | A processor rasterizer in Rust | BSD-3-Clause | The processor alone | Yes | Yes, with `alloc` and `libm` |
| [AccessKit](../research/supporting-crates-drawing.md) | Accessibility infrastructure | MIT OR Apache-2.0 | Nothing | Not applicable | The core; every adapter needs a system |
| [Taffy](../research/supporting-crates-toolkits.md) | A layout engine | MIT | Nothing | Not applicable | Yes, without any dependency for flexbox and block layout |
| [Parley and Fontique](../research/supporting-crates-toolkits.md) | Text layout and font discovery | Apache-2.0 OR MIT | Nothing | Not applicable | Yes, with `alloc` and `libm`; checked for `x86_64-unknown-none` |
| [Xilem](../research/supporting-crates-toolkits.md) | A UI toolkit on Masonry | Apache-2.0 | Nothing of its own | Not applicable | `xilem_core` |
| [Slint](../research/supporting-crates-toolkits.md) | A UI toolkit for desktops and microcontrollers | GPL-3.0 OR a royalty-free licence OR a commercial licence | Its own processor and graphics renderers | Yes | Not applicable: its licence rules it out for Inuit |
| [Iced](../research/supporting-crates-toolkits.md) | An Elm-style toolkit | MIT | wgpu, or a processor renderer in older releases | In older releases | No |
| [Makepad](../research/supporting-crates-toolkits.md) | A UI platform | MIT | Its own graphics backends | No | No |

## What the table shows

- **Few renderers can draw without an operating system.** Only the processor
  crates of Vello, tiny-skia, Taffy, Parley, AccessKit's core and the tree crate
  of Xilem build without a standard library, and none of them draws a whole
  screen for a guest on its own. Inuit's core is written for that gap.
- **One list of records for two painters is rare but proven.** Rune, Vercel's
  Native SDK and Vello's sparse strips all feed a graphics processor and the
  processor from the same data. Inuit follows them with its drawing records.
- **Calling the graphics processor directly is the norm.** GPUI, Halcyon's
  plan builder, Impeller, Ghostty and Vercel's Native SDK each keep a thin layer
  of their own above Metal, Direct3D or OpenGL. Inuit does the same and leaves a
  portable library as a fallback.
- **A compositor is a separate program from a renderer.** Core Animation,
  Flatland, Chromium's compositor and the Linux compositors move pixels between
  processes and to the screen. Inuit draws one scene; presenting it is the
  window layer's work. The [Mac window](../research/animation.md) already does this.
- **Text is the part with the most ways in.** Slug draws curves in the shader,
  Ghostty and GPUI keep a mask of every glyph, and Parley shapes before it lays
  lines out. Inuit's [current shaper](../research/text-input.md) maps characters
  to glyphs. A shared mask painter alone cannot make two shapers agree.

## What changes for Inuit

These are proposals for the [milestones](architecture.md#the-milestones), not
features already present in the scene or the guest interface.

| Question | What the comparison changes | Milestone |
| --- | --- | --- |
| [What survives a clip?](../research/clipping.md) | Keep the rectangle for quick rejection. Preserve the rounded ancestors for both painters and hit testing. An empty intersection must stay empty. | 6, scrolling and clipped content |
| [What does a field edit?](../research/text-input.md) | Keep logical text and a provisional composition range. Map shaped glyph clusters back to text so the caret and the system's candidate window follow the same layout. | 4, phone services, and 6, fields and shaping |
| [When is a frame shown?](../research/presentation.md) | Distinguish permission to start another frame, permission to reuse a buffer and evidence of display. Allow missing display feedback. | 3 and 4, windows and phones |
| [Which value moves?](../research/animation.md) | Keep the target on the element. Sample motion for the predicted display time, budget work against the submission deadline and repeat layout only when its inputs change. | 6, scrolling, and 7, steady frames |
| [What outlives a frame?](../research/guest-memory.md) | Give retained layout and glyphs caller-owned storage separate from scratch. Keep live scene bytes valid until the reader finishes, even on a cache miss. | 5, Space, and 7, reuse |
| [What survives a scroll?](../research/webrender.md) | Reuse tiles in content coordinates. Repair each returned window buffer for all changes it missed, even when no tile needs painting. | 6, scrolling, and 7, reuse |
| [Who queues the phone's buffers?](../research/android-graphics.md) | Let the Vulkan swapchain own the window queue. Use Choreographer for timing and the focused view for composed text. | 4, phones |
| [What can a Windows frame wait on?](../research/windows-graphics.md) | Use Vulkan's acquisition and submission signals. On a DXGI path, distinguish frame pacing from a fence that protects a resource. | 3, Windows, and 7, pacing |
| [What fits on a board?](../research/embedded-gpus.md) | Budget the pitched display buffers separately from records, masks and scratch. Check who owns the display before choosing a presentation path. | 3, scanout, and 5, caller-owned storage |

One case needs attention even before rounded corners. At `90366f8`, disjoint
rectangles intersect to `None` (`crates/inuit-core/src/math.rs:44–54`). Layout
passes that result to children, but also uses `None` for an unrestricted clip
(`crates/inuit-layout/src/lib.rs:52–66,433,468`). The scene then substitutes the
whole screen (`crates/inuit-scene/src/lib.rs:144–146`). A useful first test is
a clipped child wholly outside its clipped parent, yet inside the window. Its
descendants should neither paint nor receive a tap.
