# Chromium's compositor, `cc` and `viz`: a study for Inuit

Chromium splits compositing in two.
`cc` runs inside each client process, where it turns a tree of layers into tiles and then into a `CompositorFrame`.
The `viz` service, the display compositor, runs in the GPU process, where it aggregates the frames of all clients into one frame and draws it with Skia, or hands parts of it to the display hardware as overlays.
This study read the Chromium source and design documents at the revision in the table.
The repository was not cloned and nothing was built or run.

## Facts

| What | Value | Source |
| --- | --- | --- |
| Repository | `https://chromium.googlesource.com/chromium/src`, public, branch `main`. Not cloned, as the task asked. Files were read one by one through Gitiles | Read 2026-12-21 |
| Revision read | `20067b3b3d67b2c04854020f621e6c9c839a1e4b`, committed Mon Dec 21 09:27:21 2026 (Gitiles prints no time zone for this repository), subject "Roll Boca App from tfdrUBGS4q5eVdzoh... to LqayijhMUd5THww4G..." | [Commit](https://chromium.googlesource.com/chromium/src/+/20067b3b3d67b2c04854020f621e6c9c839a1e4b) |
| License | BSD-3-Clause. The file begins "Copyright 2015 The Chromium Authors" and "Redistribution and use in source and binary forms, with or without modification, are permitted provided that the following conditions are met" | [`LICENSE` L1-L5](https://chromium.googlesource.com/chromium/src/+/20067b3b3d67b2c04854020f621e6c9c839a1e4b/LICENSE#L1-L5) |
| Latest version | `MAJOR=162 MINOR=0 BUILD=8231 PATCH=0` in `chrome/VERSION` at this revision | [`chrome/VERSION` L1-L4](https://chromium.googlesource.com/chromium/src/+/20067b3b3d67b2c04854020f621e6c9c839a1e4b/chrome/VERSION#L1-L4) |
| Rust version required | Not applicable. `cc` and `viz` are written in C++ and their interfaces in Mojo | File names under `cc/`, `components/viz/` and `services/viz/public/mojom/` |
| Size | Not measured. The 63 files fetched for this study take 1,472 KB on disk | Measured with `du -sk /tmp/inuit-research-chromium` |
| Two compositors | "This directory contains a compositor, used in both the renderer and the browser. In the renderer, Blink is the client." The browser, the UI and Android use it too | [`cc/README.md` L3-L9](https://chromium.googlesource.com/chromium/src/+/20067b3b3d67b2c04854020f621e6c9c839a1e4b/cc/README.md#L3-L9) |
| Where the display compositor runs | "CompositorFrames from individual compositors are sent to the SurfaceManager (which is in the GPU process). The SurfaceAggregator combines all CompositorFrames together when asked to by the Display" | [`cc/README.md` L35-L38](https://chromium.googlesource.com/chromium/src/+/20067b3b3d67b2c04854020f621e6c9c839a1e4b/cc/README.md#L35-L38) |
| Trust model | "Unprivileged clients request connections to Viz through the privileged client such as the browser process or the window server. Furthermore, unprivileged clients may be malicious or may crash at any time." The renderer process is in the sandboxed list | [`services/viz/README.md` L16-L21](https://chromium.googlesource.com/chromium/src/+/20067b3b3d67b2c04854020f621e6c9c839a1e4b/services/viz/README.md#L16-L21), [`process-sandboxes-by-platform.md` L47-L49](https://chromium.googlesource.com/chromium/src/+/20067b3b3d67b2c04854020f621e6c9c839a1e4b/docs/security/process-sandboxes-by-platform.md#L47-L49) |
| A second frame path | A `LayerContext` mode in which "frames will automtaically be submitted by Viz based on the state of a GPU-side layer tree" | [`compositor_frame_sink.mojom` L96-L101](https://chromium.googlesource.com/chromium/src/+/20067b3b3d67b2c04854020f621e6c9c839a1e4b/services/viz/public/mojom/compositing/compositor_frame_sink.mojom#L96-L101) |

## Lessons for Inuit

Chromium's split is the part to remember: a client that can stall, a compositor that must not, and a frame of plain data between them.
A `CompositorFrame` is an ordered list of render passes, each a back-to-front list of quads that point at resources by id.
It carries its own damage rectangle, and that rectangle travels upward unchanged in meaning: a layer's update rect becomes its surface's damage, a surface's damage becomes a rectangle in the root frame, and the display draws only inside the root rectangle.
Stable content is kept in tiles that outlive the frame, and only tiles touched by an invalidation are rasterised again.
For a guest with no operating system and no GPU, the frame, the damage rectangle and the tile cache are all plain data that a CPU painter can consume.
The Mojo transport, the GPU process and the DRM calls are not, and Inuit should keep them behind the same frame type rather than inside it.

## Drawing

**Two stages.** `cc` is "responsible for taking painted inputs from its embedder, figuring out where and if they appear on screen, rasterizing and decoding and animating images from the painted input into gpu textures, and finally forwarding those textures on to the display compositor in the form of a compositor frame" ([`docs/how_cc_works.md` L11-L18](https://chromium.googlesource.com/chromium/src/+/20067b3b3d67b2c04854020f621e6c9c839a1e4b/docs/how_cc_works.md#L11-L18)).
    The renderer uses the multi-threaded form, "which allows for input and animations to be responsively handled on one thread while the other thread is busy" ([L20-L25](https://chromium.googlesource.com/chromium/src/+/20067b3b3d67b2c04854020f621e6c9c839a1e4b/docs/how_cc_works.md#L20-L25)).

**Commit and trees.** The main thread owns the `Layer` tree.
    A commit copies the structure and the data of that tree to a pending tree of `LayerImpl`s and blocks the main thread while it copies ([`cc/README.md` L11-L24](https://chromium.googlesource.com/chromium/src/+/20067b3b3d67b2c04854020f621e6c9c839a1e4b/cc/README.md#L11-L24)).
    The pending tree is where rasterisation finishes before the tree is activated, "so that all of the updates from the main thread can be displayed to the user atomically while the previous frame can be scrolled or animated" ([L17-L24](https://chromium.googlesource.com/chromium/src/+/20067b3b3d67b2c04854020f621e6c9c839a1e4b/cc/README.md#L17-L24)).
    Layers are matched across trees by id, and an activated tree becomes the recycle tree so that the next commit reuses its objects ([`how_cc_works.md` L206-L218](https://chromium.googlesource.com/chromium/src/+/20067b3b3d67b2c04854020f621e6c9c839a1e4b/docs/how_cc_works.md#L206-L218)).

**Properties without a tree walk.** Instead of walking every layer, `cc` takes separate transform, clip and effect trees and gives each layer a node id in each.
    "In this way, the update is O(interesting nodes) instead of O(layers)" ([`how_cc_works.md` L106-L117](https://chromium.googlesource.com/chromium/src/+/20067b3b3d67b2c04854020f621e6c9c839a1e4b/docs/how_cc_works.md#L106-L117)).

**The frame.** "A CompositorFrame struct contains the complete output of a compositor meant for display.
    A CompositorFrame consists of a series of DrawQuads that describe placement of textures, solid colors, overlays and other CompositorFrames within an area specified by the parent compositor." It holds metadata, a resource list and the render pass list, and the last pass is the root into which all others are drawn ([`compositor_frame.h` L24-L30](https://chromium.googlesource.com/chromium/src/+/20067b3b3d67b2c04854020f621e6c9c839a1e4b/components/viz/common/quads/compositor_frame.h#L24-L30), [L65-L70](https://chromium.googlesource.com/chromium/src/+/20067b3b3d67b2c04854020f621e6c9c839a1e4b/components/viz/common/quads/compositor_frame.h#L65-L70)).
    Passes are ordered so that a pass that depends on another comes after it, and quads inside a pass are back to front ([`how_cc_works.md` L352-L356](https://chromium.googlesource.com/chromium/src/+/20067b3b3d67b2c04854020f621e6c9c839a1e4b/docs/how_cc_works.md#L352-L356)).
    "Drawing" in `cc` means building this frame, and "Swap" means submitting it ([L46-L49](https://chromium.googlesource.com/chromium/src/+/20067b3b3d67b2c04854020f621e6c9c839a1e4b/docs/how_cc_works.md#L46-L49)).
    The active tree submits it through `LayerTreeFrameSink::SubmitCompositorFrame` ([`layer_tree_host_impl.cc` L3046-L3048](https://chromium.googlesource.com/chromium/src/+/20067b3b3d67b2c04854020f621e6c9c839a1e4b/cc/trees/layer_tree_host_impl.cc#L3046-L3048)).

**How a sandboxed renderer submits.** The client library submits over the `CompositorFrameSink` Mojo interface.
    "A CompositorFrame contains the complete output meant for display.
    Each time a client has a graphical update, and receives an OnBeginFrame, it is responsible for creating a CompositorFrame" ([`compositor_frame_sink.mojom` L53-L58](https://chromium.googlesource.com/chromium/src/+/20067b3b3d67b2c04854020f621e6c9c839a1e4b/services/viz/public/mojom/compositing/compositor_frame_sink.mojom#L53-L58)).
    `SubmitCompositorFrame` takes a `LocalSurfaceId`, the frame and an optional hit-test region list, and the frame "will be presented to screen the next time frames from all CompositorFrameSinks are aggregated" ([L66-L84](https://chromium.googlesource.com/chromium/src/+/20067b3b3d67b2c04854020f621e6c9c839a1e4b/services/viz/public/mojom/compositing/compositor_frame_sink.mojom#L66-L84)).
    The resources are either GL textures or shared memory: "If a context_provider() is present, frames should be submitted with OpenGL resources ...
    If not, then SharedMemory resources should be used" ([`layer_tree_frame_sink.h` L41-L46](https://chromium.googlesource.com/chromium/src/+/20067b3b3d67b2c04854020f621e6c9c839a1e4b/cc/trees/layer_tree_frame_sink.h#L41-L46)).
    The service returns resources and an acknowledgement, which "provides backpressure from the display compositor so that frames are submitted only at the rate it can handle them", and a client that does not answer a begin frame is throttled ([`compositor_frame_sink.mojom` L117-L134](https://chromium.googlesource.com/chromium/src/+/20067b3b3d67b2c04854020f621e6c9c839a1e4b/services/viz/public/mojom/compositing/compositor_frame_sink.mojom#L117-L134)).
    The service assumes the data is hostile: "Clients are assumed to be untrusted and so a client may not submit a CompositorFrame to satisfy the dependency of the parent" ([`surface.h` L86-L91](https://chromium.googlesource.com/chromium/src/+/20067b3b3d67b2c04854020f621e6c9c839a1e4b/components/viz/service/surfaces/surface.h#L86-L91)), and `cc/paint` exists because Skia did not want to handle a malicious renderer changing shared memory while it is read ([`how_cc_works.md` L292-L296](https://chromium.googlesource.com/chromium/src/+/20067b3b3d67b2c04854020f621e6c9c839a1e4b/docs/how_cc_works.md#L292-L296)).

**Surfaces.** "A Surface is a representation of a sequence of CompositorFrames with a common set of properties uniquely identified by a SurfaceId." It holds a few uncommitted frames, at most one pending frame and one active frame.
    A pending frame waits until the surfaces it depends on have frames, or until a deadline passes ([`surface.h` L56-L91](https://chromium.googlesource.com/chromium/src/+/20067b3b3d67b2c04854020f621e6c9c839a1e4b/components/viz/service/surfaces/surface.h#L56-L91)).
    One frame embeds another with a `SurfaceDrawQuad`, which is how Blink embeds an out-of-process iframe ([`how_cc_works.md` L157-L162](https://chromium.googlesource.com/chromium/src/+/20067b3b3d67b2c04854020f621e6c9c839a1e4b/docs/how_cc_works.md#L157-L162)).

**Aggregation.** The `Display` asks the `SurfaceAggregator` to aggregate the root surface ([`display.cc` L842-L845](https://chromium.googlesource.com/chromium/src/+/20067b3b3d67b2c04854020f621e6c9c839a1e4b/components/viz/service/display/display.cc#L842-L845)).
    For each `SurfaceDrawQuad` the aggregator takes the active frame of that surface, copies its quads into the embedding pass with a new shared quad state that applies the quad's transform and clip ([`surface_aggregator.cc` L187-L196](https://chromium.googlesource.com/chromium/src/+/20067b3b3d67b2c04854020f621e6c9c839a1e4b/components/viz/service/display/surface_aggregator.cc#L187-L196), [L723-L765](https://chromium.googlesource.com/chromium/src/+/20067b3b3d67b2c04854020f621e6c9c839a1e4b/components/viz/service/display/surface_aggregator.cc#L723-L765)).
    A missing or fallback surface draws a solid colour or stretched content, so its whole rectangle counts as damage.

**Drawing the aggregated frame.** The display draws only if the root pass has damage and its size matches the output, then calls `renderer_->DrawFrame` with the passes and the surface damage list ([`display.cc` L903-L932](https://chromium.googlesource.com/chromium/src/+/20067b3b3d67b2c04854020f621e6c9c839a1e4b/components/viz/service/display/display.cc#L903-L932), [L963-L966](https://chromium.googlesource.com/chromium/src/+/20067b3b3d67b2c04854020f621e6c9c839a1e4b/components/viz/service/display/display.cc#L963-L966)).
    Quads covered by quads in front are removed first by the occlusion culler ([L941](https://chromium.googlesource.com/chromium/src/+/20067b3b3d67b2c04854020f621e6c9c839a1e4b/components/viz/service/display/display.cc#L941)).
    The renderer is Skia, GL or software ([`cc/README.md` L75-L79](https://chromium.googlesource.com/chromium/src/+/20067b3b3d67b2c04854020f621e6c9c839a1e4b/cc/README.md#L75-L79)).
    The display compositor itself "uses Gpu or software to composite a set of frames, from multiple clients, into a single backing store" ([`components/viz/README.md` L106-L110](https://chromium.googlesource.com/chromium/src/+/20067b3b3d67b2c04854020f621e6c9c839a1e4b/components/viz/README.md#L106-L110)).

**Damage, from layer to screen.** `DamageTracker` computes, for each render surface, "the region of the surface that may have changed and needs to be redrawn", which is used "to scissor what is actually drawn" ([`damage_tracker.cc` L32-L38](https://chromium.googlesource.com/chromium/src/+/20067b3b3d67b2c04854020f621e6c9c839a1e4b/cc/trees/damage_tracker.cc#L32-L38)).
    A layer adds its whole new rectangle and its old rectangle when a property changed, or only its update rect when it was repainted ([L385-L463](https://chromium.googlesource.com/chromium/src/+/20067b3b3d67b2c04854020f621e6c9c839a1e4b/cc/trees/damage_tracker.cc#L385-L463)).
    Layers are visited in draw order, and "as soon as all of a surface's contributors have been visited, the surface's own damage is computed and then added to its target's accumulated damage", so the damage climbs from each surface to its parent until the root ([L63-L72](https://chromium.googlesource.com/chromium/src/+/20067b3b3d67b2c04854020f621e6c9c839a1e4b/cc/trees/damage_tracker.cc#L63-L72), [L151-L162](https://chromium.googlesource.com/chromium/src/+/20067b3b3d67b2c04854020f621e6c9c839a1e4b/cc/trees/damage_tracker.cc#L151-L162)).
    In `viz` the aggregator takes a surface's root-pass damage rectangle, transforms it into the root target space and appends it to the surface damage list ([`surface_aggregator.cc` L508-L540](https://chromium.googlesource.com/chromium/src/+/20067b3b3d67b2c04854020f621e6c9c839a1e4b/components/viz/service/display/surface_aggregator.cc#L508-L540)).
    The display then draws only inside the root pass's `damage_rect` ([`display.cc` L904-L906](https://chromium.googlesource.com/chromium/src/+/20067b3b3d67b2c04854020f621e6c9c839a1e4b/components/viz/service/display/display.cc#L904-L906)).
    The design document gives the reason: damage "allows for partial swap, where only the parts of the final CompositorFrame that touch the screen are drawn ...
    which saves quite a bit of power for small bits of damage" ([`cc/README.md` L169-L176](https://chromium.googlesource.com/chromium/src/+/20067b3b3d67b2c04854020f621e6c9c839a1e4b/cc/README.md#L169-L176)).
    A second tracker, `DisplayDamageTracker`, watches which surfaces received a begin frame and have not answered, and "Used by DisplayScheduler to determine frame deadlines" ([`display_damage_tracker.h` L26-L29](https://chromium.googlesource.com/chromium/src/+/20067b3b3d67b2c04854020f621e6c9c839a1e4b/components/viz/service/display/display_damage_tracker.h#L26-L29)).

**Tiles.** A `PictureLayer` holds painted content.
    At each raster scale it is covered by a `PictureLayerTiling`, "a sparse 2d regular tiling of the content at a particular scale", and each tile "represents potential content" ([`how_cc_works.md` L119-L128](https://chromium.googlesource.com/chromium/src/+/20067b3b3d67b2c04854020f621e6c9c839a1e4b/docs/how_cc_works.md#L119-L128)).
    "A PictureLayerImpl indirectly owns a sparse set of Tiles to represent its rasterizable content.
    When tiles are invalidated, they are replaced with new tiles" ([`cc/README.md` L185-L190](https://chromium.googlesource.com/chromium/src/+/20067b3b3d67b2c04854020f621e6c9c839a1e4b/cc/README.md#L185-L190)).
    A tiling can share tiles between the pending and the active tree everywhere outside the pending invalidation region ([`picture_layer_tiling.h` L52-L54](https://chromium.googlesource.com/chromium/src/+/20067b3b3d67b2c04854020f621e6c9c839a1e4b/cc/tiles/picture_layer_tiling.h#L52-L54)).
    So a page whose text is stable keeps its tiles while a video or a scrollbar is re-rasterised.
    `TileManager` "manages tiles, deciding which should get rasterized and which should no longer have any memory assigned to them", and schedules required, pre-paint and pre-decode work in that order ([`tile_manager.h` L65-L87](https://chromium.googlesource.com/chromium/src/+/20067b3b3d67b2c04854020f621e6c9c839a1e4b/cc/tiles/tile_manager.h#L65-L87)).
    There are two raster modes, software bitmaps and GPU textures, and a GPU that crashes too often makes "all of Chrome switches from gpu to software raster and compositing modes" ([`how_cc_works.md` L238-L248](https://chromium.googlesource.com/chromium/src/+/20067b3b3d67b2c04854020f621e6c9c839a1e4b/docs/how_cc_works.md#L238-L248)).

**Direct scanout and overlays.** The display compositor tries to hand a quad to the display hardware instead of drawing it.
    `OverlayProcessorOzone` converts each candidate to an Ozone candidate and asks the platform "which overlay candidates can be handled by DRM and based on that decide which candidates should be promoted or composited" ([`overlay_processor_ozone.cc` L272-L291](https://chromium.googlesource.com/chromium/src/+/20067b3b3d67b2c04854020f621e6c9c839a1e4b/components/viz/service/display/overlay_processor_ozone.cc#L272-L291), [L411](https://chromium.googlesource.com/chromium/src/+/20067b3b3d67b2c04854020f621e6c9c839a1e4b/components/viz/service/display/overlay_processor_ozone.cc#L411), [`overlay_processor_using_strategy.cc` L125-L128](https://chromium.googlesource.com/chromium/src/+/20067b3b3d67b2c04854020f621e6c9c839a1e4b/components/viz/service/display/overlay_processor_using_strategy.cc#L125-L128)).
    With the single-on-top strategy, a candidate that the platform accepts is committed and its quad is erased from the render pass, so the GPU never draws it ([`overlay_strategy_single_on_top.cc` L196-L215](https://chromium.googlesource.com/chromium/src/+/20067b3b3d67b2c04854020f621e6c9c839a1e4b/components/viz/service/display/overlay_strategy_single_on_top.cc#L196-L215)).

**The DRM and KMS calls on Linux.** On Linux with Ozone/DRM the frame reaches the kernel through `ui/ozone/platform/drm`.
    `DrmThread::SchedulePageFlip` asks the plane manager for planes and calls `DrmWindow::SchedulePageFlip`, which calls `HardwareDisplayController::SchedulePageFlip` ([`drm_thread.cc` L224-L256](https://chromium.googlesource.com/chromium/src/+/20067b3b3d67b2c04854020f621e6c9c839a1e4b/ui/ozone/platform/drm/gpu/drm_thread.cc#L224-L256), [`drm_window.cc` L94-L129](https://chromium.googlesource.com/chromium/src/+/20067b3b3d67b2c04854020f621e6c9c839a1e4b/ui/ozone/platform/drm/gpu/drm_window.cc#L94-L129)).
    The controller assigns one hardware plane per overlay to the CRTC through `CrtcController::AssignOverlayPlanes` ([`hardware_display_controller.cc` L232-L245](https://chromium.googlesource.com/chromium/src/+/20067b3b3d67b2c04854020f621e6c9c839a1e4b/ui/ozone/platform/drm/gpu/hardware_display_controller.cc#L232-L245), [`crtc_controller.cc` L48-L78](https://chromium.googlesource.com/chromium/src/+/20067b3b3d67b2c04854020f621e6c9c839a1e4b/ui/ozone/platform/drm/gpu/crtc_controller.cc#L48-L78)).
    In atomic mode each plane's properties are added to one request: `CRTC_ID`, `CRTC_X`, `CRTC_Y`, `CRTC_W`, `CRTC_H`, `FB_ID`, `SRC_X`, `SRC_Y`, `SRC_W`, `SRC_H`, then rotation and the input fence ([`hardware_display_plane_atomic.cc` L147-L168](https://chromium.googlesource.com/chromium/src/+/20067b3b3d67b2c04854020f621e6c9c839a1e4b/ui/ozone/platform/drm/gpu/hardware_display_plane_atomic.cc#L147-L168)).
    `DrmDevice::CommitProperties` adds `DRM_MODE_PAGE_FLIP_EVENT` so the kernel reports the flip, and `DrmWrapper::CommitProperties` calls `drmModeAtomicCommit`; a non-blocking commit that fails with `EBUSY` is retried without the non-blocking flag ([`drm_device.cc` L267-L290](https://chromium.googlesource.com/chromium/src/+/20067b3b3d67b2c04854020f621e6c9c839a1e4b/ui/ozone/platform/drm/gpu/drm_device.cc#L267-L290), [`drm_wrapper.cc` L525-L558](https://chromium.googlesource.com/chromium/src/+/20067b3b3d67b2c04854020f621e6c9c839a1e4b/ui/ozone/platform/drm/common/drm_wrapper.cc#L525-L558)).
    The legacy path calls `drmModePageFlip` with `DRM_MODE_PAGE_FLIP_EVENT`, and a mode set calls `drmModeSetCrtc` ([`drm_wrapper.cc` L560-L570](https://chromium.googlesource.com/chromium/src/+/20067b3b3d67b2c04854020f621e6c9c839a1e4b/ui/ozone/platform/drm/common/drm_wrapper.cc#L560-L570), [L138-L146](https://chromium.googlesource.com/chromium/src/+/20067b3b3d67b2c04854020f621e6c9c839a1e4b/ui/ozone/platform/drm/common/drm_wrapper.cc#L138-L146)).
    The page flip completes in `OnPageFlipComplete`, which records the presentation timestamp and keeps the planes on screen until the next flip ([`hardware_display_controller.cc` L573-L592](https://chromium.googlesource.com/chromium/src/+/20067b3b3d67b2c04854020f621e6c9c839a1e4b/ui/ozone/platform/drm/gpu/hardware_display_controller.cc#L573-L592)).

**Software output.** `SoftwareRenderer` is a `DirectRenderer` that draws quads into a canvas ([`software_renderer.h` L29-L60](https://chromium.googlesource.com/chromium/src/+/20067b3b3d67b2c04854020f621e6c9c839a1e4b/components/viz/service/display/software_renderer.h#L29-L60)).
    `SoftwareOutputDevice` "provid[es] software drawing support to OutputSurface, such as to a platform-provided window framebuffer", and returns an `SkCanvas` to draw into for a damage rectangle ([`software_output_device.h` L31-L32](https://chromium.googlesource.com/chromium/src/+/20067b3b3d67b2c04854020f621e6c9c839a1e4b/components/viz/service/display/software_output_device.h#L31-L32), [L53-L62](https://chromium.googlesource.com/chromium/src/+/20067b3b3d67b2c04854020f621e6c9c839a1e4b/components/viz/service/display/software_output_device.h#L53-L62)).
    The display compositor supports "either compositing gpu resources (textures) into a single texture/framebuffer, or software resources (bitmaps) into a single bitmap" ([`display/README.md` L5-L14](https://chromium.googlesource.com/chromium/src/+/20067b3b3d67b2c04854020f621e6c9c839a1e4b/components/viz/service/display/README.md#L5-L14)).

**Frame pacing.** A `cc::Scheduler` and its state machine decide when to commit, activate, prepare tiles and draw, and a main thread that answers late makes the scheduler draw without waiting for the commit ([`how_cc_works.md` L304-L330](https://chromium.googlesource.com/chromium/src/+/20067b3b3d67b2c04854020f621e6c9c839a1e4b/docs/how_cc_works.md#L304-L330)).
    Begin frames flow from the display compositor down to the clients, and a client answers with a frame or with `DidNotProduceFrame` ([`compositor_frame_sink.mojom` L86-L88](https://chromium.googlesource.com/chromium/src/+/20067b3b3d67b2c04854020f621e6c9c839a1e4b/services/viz/public/mojom/compositing/compositor_frame_sink.mojom#L86-L88)).

## Text and layout

Neither `cc` nor `viz` lays out or shapes text.
Blink paints text into `PaintRecord`s; `cc` rasterises those records into tiles.
The compositor only decides the scale at which to rasterise and where the result goes ([`how_cc_works.md` L35-L44](https://chromium.googlesource.com/chromium/src/+/20067b3b3d67b2c04854020f621e6c9c839a1e4b/docs/how_cc_works.md#L35-L44)).
Layout is done on the main thread by the embedder.
The one layout the compositor does is tile sizes: "for software raster tiles are roughly 256x256 px and for gpu raster tiles are roughly viewport width x one quarter viewport height" ([L128](https://chromium.googlesource.com/chromium/src/+/20067b3b3d67b2c04854020f621e6c9c839a1e4b/docs/how_cc_works.md#L128)).

## Element tree

The public API is `LayerTreeHost` and `Layer` with its derived types ([`cc/README.md` L7-L9](https://chromium.googlesource.com/chromium/src/+/20067b3b3d67b2c04854020f621e6c9c839a1e4b/cc/README.md#L7-L9)).
Layers are rectangles of content with a transform, clip and effect.
The main-thread classes derive from `cc::Layer` and the compositor-thread classes from `cc::LayerImpl`, with roughly one pair per kind: `PictureLayer`, `TextureLayer` for plugins, canvas and WebGL, `SolidColorLayer`, `SurfaceLayer` for another frame producer ([`how_cc_works.md` L93-L104](https://chromium.googlesource.com/chromium/src/+/20067b3b3d67b2c04854020f621e6c9c839a1e4b/docs/how_cc_works.md#L93-L104), [L142-L162](https://chromium.googlesource.com/chromium/src/+/20067b3b3d67b2c04854020f621e6c9c839a1e4b/docs/how_cc_works.md#L142-L162)).
Every change to a layer requests a commit through one of the `SetNeeds` methods, and a commit that finds no work is aborted early ([L69-L73](https://chromium.googlesource.com/chromium/src/+/20067b3b3d67b2c04854020f621e6c9c839a1e4b/docs/how_cc_works.md#L69-L73)).
An `ElementId` chosen by the client is a stable identity for animation across updates ([`cc/README.md` L69-L73](https://chromium.googlesource.com/chromium/src/+/20067b3b3d67b2c04854020f621e6c9c839a1e4b/cc/README.md#L69-L73)).

Across processes the tree is a graph of surfaces.
A parent's `SurfaceDrawQuad` names a `SurfaceRange`, and the child's frame is merged into the parent's pass at aggregation time ([`surface_aggregator.cc` L723-L737](https://chromium.googlesource.com/chromium/src/+/20067b3b3d67b2c04854020f621e6c9c839a1e4b/components/viz/service/display/surface_aggregator.cc#L723-L737)).
In the newer `LayerContext` mode the client sends a `LayerTreeUpdate` instead of a frame, and "a drawing subsystem ...
produces CompositorFrames on behalf of the client"; "Clients are free to describe any visual geometry they like, but this does not allow them to escape their assigned clipping rectangle on the display, nor their place within the frame hierarchy" ([`layer_context.mojom` L55-L66](https://chromium.googlesource.com/chromium/src/+/20067b3b3d67b2c04854020f621e6c9c839a1e4b/services/viz/public/mojom/compositing/layer_context.mojom#L55-L66), [L280-L288](https://chromium.googlesource.com/chromium/src/+/20067b3b3d67b2c04854020f621e6c9c839a1e4b/services/viz/public/mojom/compositing/layer_context.mojom#L280-L288)).

## Input

Scrolling and pinching are handled on the compositor thread so that they stay smooth while the main thread is busy.
"The InputHandler is a way for the embedders to interact with the input system running on the compositor thread" ([`input_handler.h` L191-L202](https://chromium.googlesource.com/chromium/src/+/20067b3b3d67b2c04854020f621e6c9c839a1e4b/cc/input/input_handler.h#L191-L202)).
The compositor changes the active tree's property tree to scroll, and input that needs a synchronous handler is passed on to Blink ([`how_cc_works.md` L51-L60](https://chromium.googlesource.com/chromium/src/+/20067b3b3d67b2c04854020f621e6c9c839a1e4b/docs/how_cc_works.md#L51-L60)).

Across processes, each frame carries hit-test data.
"HitTestManager manages the collection of HitTestRegionList objects submitted in calls to SubmitCompositorFrame" ([`hit_test_manager.h` L24-L26](https://chromium.googlesource.com/chromium/src/+/20067b3b3d67b2c04854020f621e6c9c839a1e4b/components/viz/service/hit_test/hit_test_manager.h#L24-L26)).
"HitTestAggregator assembles the list of HitTestRegion objects that define the hit test information required for one display" and sends it to a query for event targeting ([`hit_test_aggregator.h` L30-L34](https://chromium.googlesource.com/chromium/src/+/20067b3b3d67b2c04854020f621e6c9c839a1e4b/components/viz/service/hit_test/hit_test_aggregator.h#L30-L34)).
On the client, `cc` builds the region list from the active tree and skips surfaces that other layers overlap ([`hit_test_data_builder.h` L24-L45](https://chromium.googlesource.com/chromium/src/+/20067b3b3d67b2c04854020f621e6c9c839a1e4b/cc/trees/hit_test_data_builder.h#L24-L45)).
A region list is reused until a new one is submitted ([`compositor_frame_sink.mojom` L72-L73](https://chromium.googlesource.com/chromium/src/+/20067b3b3d67b2c04854020f621e6c9c839a1e4b/services/viz/public/mojom/compositing/compositor_frame_sink.mojom#L72-L73)).

## Headless rendering

`cc` can be driven without a window.
Blink web tests and sim tests "do not (always) use a scheduler and tell cc when to composite synchronously, via LayerTreeHost::CompositeForTest" ([`how_cc_works.md` L27-L29](https://chromium.googlesource.com/chromium/src/+/20067b3b3d67b2c04854020f621e6c9c839a1e4b/docs/how_cc_works.md#L27-L29)).
The display compositor can draw a software frame into a bitmap through `SoftwareOutputDevice`, and the pixel tests under `cc/trees/` render and read back.
I did not read the headless shell (`headless/`) or the pixel tests, so I do not describe how a screenshot is taken there.

## Phones, embedded devices and no_std

Nothing in `cc` or `viz` builds without an operating system.
The code is C++ on Chromium's `base`, talks between processes with Mojo, rasterises with Skia or a GPU command buffer, and reaches the screen through Skia, GL or Ozone.
Android is one of the platforms the browser compositor serves ([`cc/README.md` L3-L5](https://chromium.googlesource.com/chromium/src/+/20067b3b3d67b2c04854020f621e6c9c839a1e4b/cc/README.md#L3-L5)).

What a program can call on each layer:

| Layer | Who can reach it | Evidence |
| --- | --- | --- |
| `cc` inside a process | Any process that embeds it. It needs threads, Skia and memory, so an operating system | [`how_cc_works.md` L20-L28](https://chromium.googlesource.com/chromium/src/+/20067b3b3d67b2c04854020f621e6c9c839a1e4b/docs/how_cc_works.md#L20-L28) |
| The display compositor | A client through the Mojo `CompositorFrameSink`, which needs Mojo and a GPU process | [`compositor_frame_sink.mojom` L58](https://chromium.googlesource.com/chromium/src/+/20067b3b3d67b2c04854020f621e6c9c839a1e4b/services/viz/public/mojom/compositing/compositor_frame_sink.mojom#L58) |
| Overlays and scanout | The GPU process through Ozone; the DRM backend opens the device and issues libdrm calls, which need a kernel driver | [`drm_wrapper.cc` L525-L570](https://chromium.googlesource.com/chromium/src/+/20067b3b3d67b2c04854020f621e6c9c839a1e4b/ui/ozone/platform/drm/common/drm_wrapper.cc#L525-L570) |
| A bitmap without a GPU | Any process. The software renderer draws into an `SkCanvas` that a platform provides | [`software_output_device.h` L53-L57](https://chromium.googlesource.com/chromium/src/+/20067b3b3d67b2c04854020f621e6c9c839a1e4b/components/viz/service/display/software_output_device.h#L53-L57) |

For Inuit in the Space guest, the frame is the reusable part.
A `CompositorFrame` is plain data: passes, quads, resource ids and a damage rectangle.
Inuit's scene can be that kind of object in `no_std` Rust with `alloc`, and a CPU painter can draw it exactly as `SoftwareRenderer` draws a software frame.

## What Inuit should borrow

1. A frame as the only contract.
    The client produces a `CompositorFrame`, and nothing else about the client's tree crosses the boundary ([`compositor_frame.h` L24-L30](https://chromium.googlesource.com/chromium/src/+/20067b3b3d67b2c04854020f621e6c9c839a1e4b/components/viz/common/quads/compositor_frame.h#L24-L30)).
    Inuit's GPU and CPU painters can take one such frame.
2. Damage as a rectangle that rides with the frame.
    The frame's root pass carries its damage rectangle, and the display draws only inside it ([`display.cc` L904-L926](https://chromium.googlesource.com/chromium/src/+/20067b3b3d67b2c04854020f621e6c9c839a1e4b/components/viz/service/display/display.cc#L904-L926)).
    A CPU painter in a guest can skip untouched tiles the same way.
3. Tiles that outlive the frame.
    Tiles are replaced only where invalidated and shared between trees elsewhere ([`picture_layer_tiling.h` L52-L54](https://chromium.googlesource.com/chromium/src/+/20067b3b3d67b2c04854020f621e6c9c839a1e4b/cc/tiles/picture_layer_tiling.h#L52-L54)).
    Inuit can keep a raster cache keyed by content hash and rectangle for the stable parts of a screen.
4. A pending tree and an active tree.
    New content is rasterised into a pending tree while the active tree keeps answering scroll and animation ([`how_cc_works.md` L220-L224](https://chromium.googlesource.com/chromium/src/+/20067b3b3d67b2c04854020f621e6c9c839a1e4b/docs/how_cc_works.md#L220-L224)).
    Inuit's layout and raster work can be staged the same way so that a slow build never freezes the last good frame.
5. Treating the client as untrusted and slow.
    Frames carry backpressure and a deadline, and a missing dependency gets a fallback after a deadline ([`surface.h` L80-L91](https://chromium.googlesource.com/chromium/src/+/20067b3b3d67b2c04854020f621e6c9c839a1e4b/components/viz/service/surfaces/surface.h#L80-L91)).
    Inuit can give every embedded sub-tree a deadline and a fallback.
6. Direct scanout as a promoted quad.
    A quad accepted by the hardware is removed from the pass and nothing draws it twice ([`overlay_strategy_single_on_top.cc` L196-L215](https://chromium.googlesource.com/chromium/src/+/20067b3b3d67b2c04854020f621e6c9c839a1e4b/components/viz/service/display/overlay_strategy_single_on_top.cc#L196-L215)).

## What Inuit should avoid

1. The process model.
    Mojo, a GPU process and a privileged browser host are the base of `viz` ([`services/viz/README.md` L8-L21](https://chromium.googlesource.com/chromium/src/+/20067b3b3d67b2c04854020f621e6c9c839a1e4b/services/viz/README.md#L8-L21)).
    Inuit must work inside the host process and in a freestanding guest.
2. Skia as the only rasteriser.
    Software compositing draws through an `SkCanvas` ([`software_output_device.h` L53-L57](https://chromium.googlesource.com/chromium/src/+/20067b3b3d67b2c04854020f621e6c9c839a1e4b/components/viz/service/display/software_output_device.h#L53-L57)).
    Inuit's core must build with `alloc` only.
3. Two frame protocols at once.
    The `LayerContext` mode is bound to a frame sink that must then stop submitting frames ([`compositor_frame_sink.mojom` L96-L101](https://chromium.googlesource.com/chromium/src/+/20067b3b3d67b2c04854020f621e6c9c839a1e4b/services/viz/public/mojom/compositing/compositor_frame_sink.mojom#L96-L101)).
    Inuit should keep one frame type and one path.
4. Platform code inside the compositor decision.
    The DRM backend retries commits and treats failures with a watchdog ([`drm_wrapper.cc` L535-L555](https://chromium.googlesource.com/chromium/src/+/20067b3b3d67b2c04854020f621e6c9c839a1e4b/ui/ozone/platform/drm/common/drm_wrapper.cc#L535-L555)).
    Inuit should keep such retries in a platform module that the `no_std` core never sees.

## Not verified

- The headless shell under `headless/` and how it captures a frame. Not read.
- The pixel tests under `cc/trees/` and `components/viz/service/display/`. Only their file names were seen.
- `SurfaceManager`, `RootCompositorFrameSinkImpl` and the begin frame sources. The files were fetched but only their headers were skimmed for this study.
- The Skia renderers (`skia_renderer.cc`, `skia_output_surface.h`) and how they submit a frame to the GPU.
- The size of the repository. Not cloned and not measured.
- The time zone of the Chromium commit time. Gitiles printed none.

## Sources

All Chromium files were read at commit `20067b3b3d67b2c04854020f621e6c9c839a1e4b` through `chromium.googlesource.com` on 2026-12-21.

- Commit metadata: https://chromium.googlesource.com/chromium/src/+/refs/heads/main?format=JSON
- `LICENSE`, `chrome/VERSION`
- `cc/README.md`, `docs/how_cc_works.md`, `services/viz/README.md`, `components/viz/README.md`, `components/viz/service/display/README.md`
- `docs/security/process-sandboxes-by-platform.md`
- `services/viz/public/mojom/compositing/compositor_frame_sink.mojom`, `layer_context.mojom`, `compositor_frame.mojom`
- `components/viz/common/quads/compositor_frame.h`, `compositor_frame.cc`, `compositor_render_pass.h`
- `components/viz/service/surfaces/surface.h`, `surface.cc`
- `components/viz/service/display/surface_aggregator.h`, `surface_aggregator.cc`, `display.cc`, `display_damage_tracker.h`, `damage_tracker.cc`, `overlay_processor_ozone.h`, `overlay_processor_ozone.cc`, `overlay_processor_using_strategy.cc`, `overlay_strategy_single_on_top.cc`, `direct_renderer.cc`, `software_renderer.h`, `software_output_device.h`
- `components/viz/service/frame_sinks/root_compositor_frame_sink_impl.h`, `.cc`, `compositor_frame_sink_impl.cc`
- `components/viz/service/hit_test/hit_test_manager.h`, `hit_test_aggregator.h`
- `components/viz/service/display_embedder/README.md`
- `cc/trees/damage_tracker.h`, `damage_tracker.cc`, `layer_tree_host_impl.cc`, `layer_tree_impl.h`, `layer_tree_impl.cc`, `layer_tree_frame_sink.h`, `layer_tree_frame_sink.cc`, `hit_test_data_builder.h`, `draw_property_utils.h`
- `cc/tiles/tile.h`, `tile_manager.h`, `picture_layer_tiling.h`
- `cc/layers/picture_layer_impl.h`
- `cc/input/input_handler.h`
- `ui/ozone/platform/drm/gpu/hardware_display_controller.cc`, `hardware_display_plane_atomic.cc`, `crtc_controller.cc`, `drm_device.cc`, `drm_overlay_candidates.cc`, `drm_window.cc`, `drm_window_proxy.cc`, `drm_thread.cc`
- `ui/ozone/platform/drm/common/drm_wrapper.cc`
- `ui/ozone/public/overlay_manager_ozone.h`
- Directory listings of `components/viz/`, `components/viz/common/`, `components/viz/service/`, `cc/`, `cc/tiles/`, `cc/trees/`, `docs/gpu/`, `docs/security/`, `ui/ozone/platform/drm/gpu/` and `ui/ozone/platform/drm/common/`
