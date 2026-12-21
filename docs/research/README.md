# Renderer studies

Each renderer study describes how a renderer draws, handles text and layout, structures its element tree, takes input, renders headlessly, and reaches phones and embedded devices. It names the license and the maturity, and ends with what Inuit should borrow and what it should avoid. Every statement has a source in the document.

[The comparison table](../design/comparison.md) puts the studies side by side, and [the architecture](../design/architecture.md) is the design they lead to.

| Subject | Where | Study |
| --- | --- | --- |
| Rune | https://github.com/anomalyco/rune | `rune.md` |
| Masonry | `masonry/` in https://github.com/linebender/xilem | `masonry.md` |
| GPUI and gpui-ce | https://github.com/zed-industries/gpui and the `gpui-ce` crate | `gpui.md` |
| Skia | https://github.com/google/skia | `skia.md` |
| Fabric | `ReactCommon/react/renderer` in https://github.com/facebook/react-native | `fabric.md` |
| Halcyon | https://github.com/halcyon-framework/halcyon | `halcyon.md` |
| Native UI and the Native SDK from Vercel Labs, a toolkit in Zig | https://github.com/vercel-labs/native | `vercel-native.md` |
| The `ui` library of Vercel Labs, a library in TypeScript for agents that drive a page, which is another repository | https://github.com/vercel-labs/ui | `vercel-ui.md` |
| Core Animation | Apple's documentation and session transcripts | `core-animation.md` |
| Fuchsia's Scenic and Flatland | https://fuchsia.googlesource.com and https://fuchsia.dev | `fuchsia-flatland.md` |
| Chromium's compositor | `viz` and `cc` in https://chromium.googlesource.com/chromium/src | `chromium-viz.md` |
| The kernel's graphics interface | DRM and KMS, read through https://github.com/Smithay/smithay and wlroots | `linux-drm-compositors.md` |
| WebRender | `gfx/wr` in https://github.com/mozilla-firefox/firefox | [webrender.md](webrender.md) |
| Android graphics | Android NDK, SurfaceFlinger and Vulkan | [android-graphics.md](android-graphics.md) |
| Windows graphics | Vulkan, Direct3D 12, DXGI, composition and DirectWrite | [windows-graphics.md](windows-graphics.md) |
| Embedded graphics processors | EGL, OpenGL ES, Vulkan display, DRM and LVGL | [embedded-gpus.md](embedded-gpus.md) |
| Vello's sparse strips | `vello_cpu`, `vello_hybrid`, `vello_common` and `vello_encoding` in https://github.com/linebender/vello | `vello-sparse-strips.md` |
| Impeller | `engine` in https://github.com/flutter/flutter | `impeller.md` |
| Clay | https://github.com/nicbarker/clay | `clay.md` |
| Ghostty | https://github.com/ghostty-org/ghostty | `ghostty.md` |
| Slug | https://github.com/EricLengyel/Slug and its documentation | `slug.md` |
| Supporting crates for drawing | wgpu, Vello, WebRender, tiny-skia and AccessKit | `supporting-crates-drawing.md` |
| Supporting crates and toolkits | Xilem, Taffy, Parley, Fontique, Slint, Iced and Makepad | `supporting-crates-toolkits.md` |
| Rive Renderer | `pls` in https://github.com/rive-app/rive-runtime | `rive-renderer.md` |

Each study below traces one question across renderers and ends with the
[milestones](../design/architecture.md#the-milestones) where Inuit can use the answers.

| Subject | Where | Study |
| --- | --- | --- |
| Rounded and nested clipping | Skia, WebRender, Vello and Metal | `clipping.md` |
| Text shaping and input methods | HarfBuzz, Parley, Core Text and the five host platforms | `text-input.md` |
| Putting a frame on screen | DRM and KMS, Wayland, X11, Core Animation, DXGI, DirectComposition and SurfaceFlinger | `presentation.md` |
| Animation and a steady frame | Core Animation, Rune's springs and Inuit's window loop | `animation.md` |
| Memory in a guest with no operating system | Arenas, caller-owned caches and Space's scene interface | `guest-memory.md` |

The companion screen of Rover as a fixture for any renderer is described in `rune.md` under "Fixture". The fixture itself stays in Rover's checkout.
