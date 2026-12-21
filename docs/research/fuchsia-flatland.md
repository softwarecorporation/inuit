# Fuchsia's Scenic and Flatland: a study for Inuit

Flatland is the 2D composition API of Scenic, the Fuchsia system compositor.
A client builds a graph of transforms that carry images, solid colours or the view of another client, and commits the whole graph with one call, `Present()`.
Scenic is a separate system service.
It joins the graphs of all clients into one scene graph and presents a frame at each vsync, either by handing client images straight to the display hardware or by compositing them with Vulkan.
This study read the Fuchsia source and documentation at the revision in the table. Nothing was built or run.

## Facts

| What | Value | Source |
| --- | --- | --- |
| Repository | `https://fuchsia.googlesource.com/fuchsia`, public, branch `main` | Gitiles, read 2026-12-21 |
| Revision read | `41ff300e729daa6be126fa99a87579cf87e42c25`, committed Mon Dec 21 00:51:41 2026 -0800, subject "[honeydew] Register non-retriable errors instead of Mobly" | [Commit](https://fuchsia.googlesource.com/fuchsia/+/41ff300e729daa6be126fa99a87579cf87e42c25) |
| License | BSD-3-Clause. The file begins "Copyright 2019 The Fuchsia Authors. Redistribution and use in source and binary forms, with or without modification, are permitted provided that the following conditions are met". Each FIDL file says "Use of this source code is governed by a BSD-style license that can be found in the LICENSE file" | [`LICENSE` L1-L5](https://fuchsia.googlesource.com/fuchsia/+/41ff300e729daa6be126fa99a87579cf87e42c25/LICENSE#L1-L5), [`flatland.fidl` L1-L3](https://fuchsia.googlesource.com/fuchsia/+/41ff300e729daa6be126fa99a87579cf87e42c25/sdk/fidl/fuchsia.ui.composition/flatland.fidl#L1-L3) |
| Latest version | No release number. The tree is read at a commit. The API is versioned by API level inside the FIDL: `@available(added=7)` for the library, `@available(added=HEAD)` for the newest methods | [`overview.fidl` L4-L5](https://fuchsia.googlesource.com/fuchsia/+/41ff300e729daa6be126fa99a87579cf87e42c25/sdk/fidl/fuchsia.ui.composition/overview.fidl#L4-L5), [`flatland.fidl` L477-L478](https://fuchsia.googlesource.com/fuchsia/+/41ff300e729daa6be126fa99a87579cf87e42c25/sdk/fidl/fuchsia.ui.composition/flatland.fidl#L477-L478) |
| Rust version required | Not applicable. Scenic is written in C++ and its client API in FIDL | File names under `src/ui/scenic/lib/flatland/` and `sdk/fidl/fuchsia.ui.composition/` |
| Size | The whole tree was not cloned and not measured. The 34 files fetched for this study take 792 KB on disk | Measured with `du -sk /tmp/inuit-research-fuchsia` |
| What it is | "Scenic is a system service whose primary responsibility is managing a global scene graph which is shared by all apps on the platform, along with the SysUI" | [`index.md` L5-L6](https://fuchsia.googlesource.com/fuchsia/+/41ff300e729daa6be126fa99a87579cf87e42c25/docs/concepts/ui/scenic/index.md#L5-L6) |
| Scene graph API | Flatland is "Scenic's 2D composition API". It is "Retained mode". The older Gfx API is deprecated and one scene graph at a time can exist | [`flatland/index.md` L3-L10](https://fuchsia.googlesource.com/fuchsia/+/41ff300e729daa6be126fa99a87579cf87e42c25/docs/concepts/ui/scenic/flatland/index.md#L3-L10), [`index.md` L110-L116](https://fuchsia.googlesource.com/fuchsia/+/41ff300e729daa6be126fa99a87579cf87e42c25/docs/concepts/ui/scenic/index.md#L110-L116) |
| Two API generations | The classic `Flatland` protocol and an opt-in `Flatland2` protocol with layers. Many classic methods are marked `@available(deprecated=33)` | [`flatland2.fidl` L259-L293](https://fuchsia.googlesource.com/fuchsia/+/41ff300e729daa6be126fa99a87579cf87e42c25/sdk/fidl/fuchsia.ui.composition/flatland2.fidl#L259-L293), [`flatland.fidl` L1052-L1053](https://fuchsia.googlesource.com/fuchsia/+/41ff300e729daa6be126fa99a87579cf87e42c25/sdk/fidl/fuchsia.ui.composition/flatland.fidl#L1052-L1053) |
| Processes | "Flatland Graphs are both hierarchical, and distributed. Graphs from different Flatland sessions may be connected together, allowing multiple processes to be involved in authoring content" | [`flatland.fidl` L464-L466](https://fuchsia.googlesource.com/fuchsia/+/41ff300e729daa6be126fa99a87579cf87e42c25/sdk/fidl/fuchsia.ui.composition/flatland.fidl#L464-L466) |

## Lessons for Inuit

A guest without an operating system cannot run Scenic, which needs Zircon channels, sysmem, Vulkan and a display coordinator.
What it can take is the shape of the data that moves between a client and a compositor.
Flatland commits every command at one `Present()` into a read-only snapshot of plain values, and the render thread reads only snapshots, so a stalled client never holds up a frame.
Each commit carries fences: one that gates the update, one that says when a buffer may be reused, and one that reports that the frame was shown.
The same frame is resolved once into a flat list of layers, and that one list feeds both the display hardware and the Vulkan renderer, so the direct path is an optimisation and the GPU path is the fallback, never the reverse.

## Drawing

**The graph.** A Flatland session holds transforms.
    A transform can have children and at most one piece of content: an image, a solid fill, a layer stack or a viewport into another session.
    Content is drawn back to front, starting with the root transform and then each child in the order the children were added ([`flatland.fidl` L620-L636](https://fuchsia.googlesource.com/fuchsia/+/41ff300e729daa6be126fa99a87579cf87e42c25/sdk/fidl/fuchsia.ui.composition/flatland.fidl#L620-L636)).
    Transform attributes are applied in a fixed order: scale, orientation, translation, then clipping, and the effect accumulates up to the root ([L646-L657](https://fuchsia.googlesource.com/fuchsia/+/41ff300e729daa6be126fa99a87579cf87e42c25/sdk/fidl/fuchsia.ui.composition/flatland.fidl#L646-L657)).
    Opacity is a per-transform value multiplied with the parent's value and applied to each child on its own, which is not group opacity ([L689-L697](https://fuchsia.googlesource.com/fuchsia/+/41ff300e729daa6be126fa99a87579cf87e42c25/sdk/fidl/fuchsia.ui.composition/flatland.fidl#L689-L697)).
    There is no Z axis ([L25-L29](https://fuchsia.googlesource.com/fuchsia/+/41ff300e729daa6be126fa99a87579cf87e42c25/sdk/fidl/fuchsia.ui.composition/flatland.fidl#L25-L29)).

**Commands and commit.** "All functions in this protocol are feed-forward.
    The operations they represent are not fully executed until [`Present`] is called" ([`flatland.fidl` L468-L469](https://fuchsia.googlesource.com/fuchsia/+/41ff300e729daa6be126fa99a87579cf87e42c25/sdk/fidl/fuchsia.ui.composition/flatland.fidl#L468-L469)).
    An error in a command closes the channel ([L494-L495](https://fuchsia.googlesource.com/fuchsia/+/41ff300e729daa6be126fa99a87579cf87e42c25/sdk/fidl/fuchsia.ui.composition/flatland.fidl#L494-L495)).
    Each session runs on its own thread and dispatcher and talks to the render thread through the snapshot mechanism ([`flatland.h` L51-L54](https://fuchsia.googlesource.com/fuchsia/+/41ff300e729daa6be126fa99a87579cf87e42c25/src/ui/scenic/lib/flatland/flatland.h#L51-L54)).

**The local graph.** On `Present()` the session runs `ComputeAndCleanup` over its transform graph.
    The result is a depth-first list of transforms, each with a child count, plus the edges that would form cycles and the transforms that went out of scope ([`transform_graph.h` L39-L44](https://fuchsia.googlesource.com/fuchsia/+/41ff300e729daa6be126fa99a87579cf87e42c25/src/ui/scenic/lib/flatland/transform_graph.h#L39-L44), [L111-L127](https://fuchsia.googlesource.com/fuchsia/+/41ff300e729daa6be126fa99a87579cf87e42c25/src/ui/scenic/lib/flatland/transform_graph.h#L111-L127)).
    A cycle is not repaired.
    The session is closed with `BAD_OPERATION` ([`flatland.cc` L601-L612](https://fuchsia.googlesource.com/fuchsia/+/41ff300e729daa6be126fa99a87579cf87e42c25/src/ui/scenic/lib/flatland/flatland.cc#L601-L612)).

**The snapshot.** The session then fills an `UberStruct`: the local topology, each transform's local matrix, opacity, clip regions, hit regions, layers and layer stacks, the view reference and a debug name.
    "Because the UberStruct represents a snapshot of the local state of a Flatland instance, it must be stateless ...
    it contains only value data" ([`uber_struct.h` L124-L129](https://fuchsia.googlesource.com/fuchsia/+/41ff300e729daa6be126fa99a87579cf87e42c25/src/ui/scenic/lib/flatland/uber_struct.h#L124-L129), fields at [L153-L191](https://fuchsia.googlesource.com/fuchsia/+/41ff300e729daa6be126fa99a87579cf87e42c25/src/ui/scenic/lib/flatland/uber_struct.h#L153-L191)).
    The snapshot is pushed to a queue, link changes are applied, and the frame is scheduled with the presenter ([`flatland.cc` L858-L873](https://fuchsia.googlesource.com/fuchsia/+/41ff300e729daa6be126fa99a87579cf87e42c25/src/ui/scenic/lib/flatland/flatland.cc#L858-L873)).

**The global scene.** The `Engine` builds a display list for the compositor "to insulate it from needing to know anything about the Flatland scene graph" ([`engine.h` L38-L39](https://fuchsia.googlesource.com/fuchsia/+/41ff300e729daa6be126fa99a87579cf87e42c25/src/ui/scenic/lib/flatland/engine/engine.h#L38-L39)).
    When a frame needs a full rebuild it computes, in order, the global topology from all snapshots and the link map, the global matrices, the clip regions, the opacity values and the resolved layer stacks.
    If nothing transform-level changed, it reuses the cached state ([`engine.cc` L770-L798](https://fuchsia.googlesource.com/fuchsia/+/41ff300e729daa6be126fa99a87579cf87e42c25/src/ui/scenic/lib/flatland/engine/engine.cc#L770-L798), [`engine.h` L42-L44](https://fuchsia.googlesource.com/fuchsia/+/41ff300e729daa6be126fa99a87579cf87e42c25/src/ui/scenic/lib/flatland/engine/engine.h#L42-L44)).
    Layers outside the display are culled ([`engine.cc` L698-L701](https://fuchsia.googlesource.com/fuchsia/+/41ff300e729daa6be126fa99a87579cf87e42c25/src/ui/scenic/lib/flatland/engine/engine.cc#L698-L701)).

**Two ways to put a frame on screen.** `DisplayCompositor` "composites Flatland render data onto displays either by direct hardware scanout via `CoordinatorProxy` or by GPU composition via `Renderer`".
    A frame ends as `kDirectToDisplay`, `kGpuComposition` or `kFailure` ([`display_compositor.h` L50-L57](https://fuchsia.googlesource.com/fuchsia/+/41ff300e729daa6be126fa99a87579cf87e42c25/src/ui/scenic/lib/flatland/engine/display_compositor.h#L50-L57)).
    The Scenic overview says the same: it "can present client images directly to the display controller, without powering up the GPU" and "dynamically decides each frame" ([`index.md` L28-L32](https://fuchsia.googlesource.com/fuchsia/+/41ff300e729daa6be126fa99a87579cf87e42c25/docs/concepts/ui/scenic/index.md#L28-L32)).

The direct path tries the cheapest checks first: skip it when configuration forces the GPU; check hardware layer capacity; check that every image has a display import; validate the layout without images; then send the missing imports and wait, and on success bind the images and commit ([`image_import/DESIGN.md` L363-L378](https://fuchsia.googlesource.com/fuchsia/+/41ff300e729daa6be126fa99a87579cf87e42c25/src/ui/scenic/lib/flatland/image_import/DESIGN.md#L363-L378)).
The code calls `SetLayerImage` for each image layer and then `CommitValidatedConfig` ([`display_compositor.cc` L753-L772](https://fuchsia.googlesource.com/fuchsia/+/41ff300e729daa6be126fa99a87579cf87e42c25/src/ui/scenic/lib/flatland/engine/display_compositor.cc#L753-L772)).
Any failure falls back to the GPU.

**Vulkan.** The GPU path uses `VkRenderer`, "the Flatland Renderer interface that relies on Escher and by extension the Vulkan API" ([`vk_renderer.h` L47-L48](https://fuchsia.googlesource.com/fuchsia/+/41ff300e729daa6be126fa99a87579cf87e42c25/src/ui/scenic/lib/flatland/renderer/vk_renderer.h#L47-L48)).
    "Escher is how we access Vulkan on the main thread" ([L194-L195](https://fuchsia.googlesource.com/fuchsia/+/41ff300e729daa6be126fa99a87579cf87e42c25/src/ui/scenic/lib/flatland/renderer/vk_renderer.h#L194-L195)).
    Because any frame may fall back to the GPU, every client image must be GPU-readable: the renderer's Vulkan constraints are bound to the client's buffer collection, and display constraints are only a preference ([`image_import/DESIGN.md` L68-L78](https://fuchsia.googlesource.com/fuchsia/+/41ff300e729daa6be126fa99a87579cf87e42c25/src/ui/scenic/lib/flatland/image_import/DESIGN.md#L68-L78)).

**Presenting a frame and waiting for it.** A presentation request is one call to `Present()` ([`frame_scheduling.md` L10-L12](https://fuchsia.googlesource.com/fuchsia/+/41ff300e729daa6be126fa99a87579cf87e42c25/docs/concepts/ui/scenic/frame_scheduling.md#L10-L12)).
    Scenic keeps one queue per client and places the request in it when all its acquire fences have signaled ([L16-L23](https://fuchsia.googlesource.com/fuchsia/+/41ff300e729daa6be126fa99a87579cf87e42c25/docs/concepts/ui/scenic/frame_scheduling.md#L16-L23)).
    It picks the earliest requested presentation time, wakes in time for a vsync at or after it, and applies the requests whose time has come.
    Requests that arrive after this "latch point" wait for a later frame ([L27-L44](https://fuchsia.googlesource.com/fuchsia/+/41ff300e729daa6be126fa99a87579cf87e42c25/docs/concepts/ui/scenic/frame_scheduling.md#L27-L44)).
    "After applying all relevant updates Scenic renders the next frame and then waits for the display to return the vsync signal, at which point it wakes up and signals all clients whose requests were handled" ([L50-L53](https://fuchsia.googlesource.com/fuchsia/+/41ff300e729daa6be126fa99a87579cf87e42c25/docs/concepts/ui/scenic/frame_scheduling.md#L50-L53)).
    Several squashable requests may be merged into one frame; an unsquashable request is shown for at least one vsync interval ([L59-L77](https://fuchsia.googlesource.com/fuchsia/+/41ff300e729daa6be126fa99a87579cf87e42c25/docs/concepts/ui/scenic/frame_scheduling.md#L59-L77)).

**Fences.** `PresentArgs` carries a requested presentation time in nanoseconds on the monotonic clock, acquire fences that must signal before the commands run, release fences that signal when resources are safe to reuse, an `unsquashable` flag and present fences ([`flatland.fidl` L279-L357](https://fuchsia.googlesource.com/fuchsia/+/41ff300e729daa6be126fa99a87579cf87e42c25/sdk/fidl/fuchsia.ui.composition/flatland.fidl#L279-L357)).
    Release fences signal "when the local scene graph (checkpointed at this Present) has been integrated into the global scene graph, and the global scene has been displayed on screen" ([L306-L310](https://fuchsia.googlesource.com/fuchsia/+/41ff300e729daa6be126fa99a87579cf87e42c25/sdk/fidl/fuchsia.ui.composition/flatland.fidl#L306-L310)).
    The timing differs by path: for a GPU-composited frame the fences can be signaled "as soon as Vulkan is finished rendering the frame"; for direct scanout "the fences cannot be signaled until the next frame is displayed on-screen" ([`release_fence_manager.h` L26-L32](https://fuchsia.googlesource.com/fuchsia/+/41ff300e729daa6be126fa99a87579cf87e42c25/src/ui/scenic/lib/flatland/engine/release_fence_manager.h#L26-L32)).
    Present fences are signaled when the frame "is reported as displayed by the display hardware", and the vsync timestamp is written into each counter ([`flatland.fidl` L351-L353](https://fuchsia.googlesource.com/fuchsia/+/41ff300e729daa6be126fa99a87579cf87e42c25/sdk/fidl/fuchsia.ui.composition/flatland.fidl#L351-L353)).
    The compositor reports each vsync to `OnVsync` ([`display_compositor.cc` L794-L795](https://fuchsia.googlesource.com/fuchsia/+/41ff300e729daa6be126fa99a87579cf87e42c25/src/ui/scenic/lib/flatland/engine/display_compositor.cc#L794-L795)).

**Backpressure.** A client may only call `Present()` when it holds a present credit.
    Each `Present()` uses one credit and earns one `OnNextFrameBegin` event, which returns additional credits and the predicted future presentation times, and one `OnFramePresented` event ([`flatland.fidl` L500-L535](https://fuchsia.googlesource.com/fuchsia/+/41ff300e729daa6be126fa99a87579cf87e42c25/sdk/fidl/fuchsia.ui.composition/flatland.fidl#L500-L535), [`OnNextFrameBeginValues` L378-L389](https://fuchsia.googlesource.com/fuchsia/+/41ff300e729daa6be126fa99a87579cf87e42c25/sdk/fidl/fuchsia.ui.composition/flatland.fidl#L378-L389)).
    Calling with no credits closes the channel ([L504-L505](https://fuchsia.googlesource.com/fuchsia/+/41ff300e729daa6be126fa99a87579cf87e42c25/sdk/fidl/fuchsia.ui.composition/flatland.fidl#L504-L505)).

**Flatland2.** The newer opt-in API replaces content on transforms with layers.
    "A Layer is a type of Content that composites either a single Image or a solid color.
    It separates visual properties ...
    from the raw pixel data" ([`flatland2.fidl` L293-L304](https://fuchsia.googlesource.com/fuchsia/+/41ff300e729daa6be126fa99a87579cf87e42c25/sdk/fidl/fuchsia.ui.composition/flatland2.fidl#L293-L304)).
    Layers go into stacks of at most 32 layers, and a stack or a viewport is attached to a transform ([L32-L33](https://fuchsia.googlesource.com/fuchsia/+/41ff300e729daa6be126fa99a87579cf87e42c25/sdk/fidl/fuchsia.ui.composition/flatland2.fidl#L32-L33), [L227-L235](https://fuchsia.googlesource.com/fuchsia/+/41ff300e729daa6be126fa99a87579cf87e42c25/sdk/fidl/fuchsia.ui.composition/flatland2.fidl#L227-L235)).
    A layer may carry damage and visibility hints, which are "Ignorable by Design" and must be correct or the display may show stale regions ([L90-L98](https://fuchsia.googlesource.com/fuchsia/+/41ff300e729daa6be126fa99a87579cf87e42c25/sdk/fidl/fuchsia.ui.composition/flatland2.fidl#L90-L98), [L190-L204](https://fuchsia.googlesource.com/fuchsia/+/41ff300e729daa6be126fa99a87579cf87e42c25/sdk/fidl/fuchsia.ui.composition/flatland2.fidl#L190-L204)).
    Both API generations produce the same `UberStruct` layers ([`uber_struct.h` L24-L32](https://fuchsia.googlesource.com/fuchsia/+/41ff300e729daa6be126fa99a87579cf87e42c25/src/ui/scenic/lib/flatland/uber_struct.h#L24-L32)).

## Text and layout

Scenic draws no text.
A Flatland image is "a bitmap backed by a specific VMO in a BufferCollection" ([`flatland.fidl` L897-L914](https://fuchsia.googlesource.com/fuchsia/+/41ff300e729daa6be126fa99a87579cf87e42c25/sdk/fidl/fuchsia.ui.composition/flatland.fidl#L897-L914)).
The client renders text into its own buffer.

Layout is also the client's job. The compositor tells a child view its size.
`LayoutInfo.logical_size` is "the layout size of a View in logical pixels, defined by the parent's call to SetViewportProperties", and "the logical size also serves as the clip boundary of the View" ([`flatland.fidl` L101-L110](https://fuchsia.googlesource.com/fuchsia/+/41ff300e729daa6be126fa99a87579cf87e42c25/sdk/fidl/fuchsia.ui.composition/flatland.fidl#L101-L110)).
The parent sets the size and inset of a viewport ([`ViewportProperties` L239-L247](https://fuchsia.googlesource.com/fuchsia/+/41ff300e729daa6be126fa99a87579cf87e42c25/sdk/fidl/fuchsia.ui.composition/flatland.fidl#L239-L247)).
The child learns its size and its device pixel ratio before its first `Present()` and "should re-layout their content when this value changes" ([L114-L119](https://fuchsia.googlesource.com/fuchsia/+/41ff300e729daa6be126fa99a87579cf87e42c25/sdk/fidl/fuchsia.ui.composition/flatland.fidl#L114-L119)).
Images are allocated through the `Allocator` protocol and "No copies are made when transferring Image resources" ([`flatland/index.md` L50-L52](https://fuchsia.googlesource.com/fuchsia/+/41ff300e729daa6be126fa99a87579cf87e42c25/docs/concepts/ui/scenic/flatland/index.md#L50-L52)).

## Element tree

**Transforms.** "Transforms are a hierarchical piece of a Flatland graph.
    They can have children, and can reference Content" ([`flatland.fidl` L620-L622](https://fuchsia.googlesource.com/fuchsia/+/41ff300e729daa6be126fa99a87579cf87e42c25/sdk/fidl/fuchsia.ui.composition/flatland.fidl#L620-L622)).
    The client names every transform and every piece of content with a `uint64` id of its own choosing.
    Zero is never valid ([`TransformId` L256-L260](https://fuchsia.googlesource.com/fuchsia/+/41ff300e729daa6be126fa99a87579cf87e42c25/sdk/fidl/fuchsia.ui.composition/flatland.fidl#L256-L260)).
    A released transform is garbage collected once no unreleased transform reaches it, and its id may then be reused ([L1071-L1079](https://fuchsia.googlesource.com/fuchsia/+/41ff300e729daa6be126fa99a87579cf87e42c25/sdk/fidl/fuchsia.ui.composition/flatland.fidl#L1071-L1079)).
    `SetContent` with id 0 removes the content of a transform ([L1039-L1051](https://fuchsia.googlesource.com/fuchsia/+/41ff300e729daa6be126fa99a87579cf87e42c25/sdk/fidl/fuchsia.ui.composition/flatland.fidl#L1039-L1051)).

**Embedding a view from another process.** "The Viewport and View pair, together, represent the connection between two Flatland sessions.
    The Viewport is created in the parent, and the View is created in the child.
    The parent has control over how the child's View is integrated into its own View" ([`flatland.fidl` L866-L868](https://fuchsia.googlesource.com/fuchsia/+/41ff300e729daa6be126fa99a87579cf87e42c25/sdk/fidl/fuchsia.ui.composition/flatland.fidl#L866-L868)).
    The two ends are paired by tokens: a `ViewportCreationToken` on the parent side and a `ViewCreationToken` on the child side, with a `ChildViewWatcher` and a `ParentViewportWatcher` on each side ([`CreateViewport` L888-L895](https://fuchsia.googlesource.com/fuchsia/+/41ff300e729daa6be126fa99a87579cf87e42c25/sdk/fidl/fuchsia.ui.composition/flatland.fidl#L888-L895), [`CreateView2` L606-L616](https://fuchsia.googlesource.com/fuchsia/+/41ff300e729daa6be126fa99a87579cf87e42c25/sdk/fidl/fuchsia.ui.composition/flatland.fidl#L606-L616)).
    Inside Scenic the `LinkSystem` connects the two attachment points: each end is "a TransformHandle which serves as the attachment point for that end of the link" ([`link_system.h` L258-L267](https://fuchsia.googlesource.com/fuchsia/+/41ff300e729daa6be126fa99a87579cf87e42c25/src/ui/scenic/lib/flatland/link_system.h#L258-L267)).
    The parent learns whether its child has presented and the child learns whether it is attached to a display ([`ChildViewWatcher` L188-L197](https://fuchsia.googlesource.com/fuchsia/+/41ff300e729daa6be126fa99a87579cf87e42c25/sdk/fidl/fuchsia.ui.composition/flatland.fidl#L188-L197), [`ParentViewportStatus` L127-L134](https://fuchsia.googlesource.com/fuchsia/+/41ff300e729daa6be126fa99a87579cf87e42c25/sdk/fidl/fuchsia.ui.composition/flatland.fidl#L127-L134)).
    Embedding "is recursive: a component is linked to its parent the same way as it links to its child components" ([`index.md` L16-L20](https://fuchsia.googlesource.com/fuchsia/+/41ff300e729daa6be126fa99a87579cf87e42c25/docs/concepts/ui/scenic/index.md#L16-L20)).

**The root.** Only one client may attach content to the primary display, through `FlatlandDisplay.SetContent` ([`flatland.fidl` L1147-L1160](https://fuchsia.googlesource.com/fuchsia/+/41ff300e729daa6be126fa99a87579cf87e42c25/sdk/fidl/fuchsia.ui.composition/flatland.fidl#L1147-L1160)).
    On Fuchsia that client is Scene Manager, "an independent service that is responsible for presenting the system's UI" ([`index.md` L141-L144](https://fuchsia.googlesource.com/fuchsia/+/41ff300e729daa6be126fa99a87579cf87e42c25/docs/concepts/ui/scenic/index.md#L141-L144)).
    A session that has not created a View is not on the display: "Connecting to Flatland protocol does not mean the submitted content can reach display" ([`flatland/index.md` L58-L60](https://fuchsia.googlesource.com/fuchsia/+/41ff300e729daa6be126fa99a87579cf87e42c25/docs/concepts/ui/scenic/flatland/index.md#L58-L60)).

**Retained.** "A session provides a retained mode connection to the global scene graph.
    For example, if a component is quiescent, its most recently-provided frame continues to be displayed by Scenic" ([`index.md` L170-L172](https://fuchsia.googlesource.com/fuchsia/+/41ff300e729daa6be126fa99a87579cf87e42c25/docs/concepts/ui/scenic/index.md#L170-L172)).

## Input

Input reaches a client by its place in the scene graph.
"Clients are delivered input events in their view's coordinate system; Scenic transforms inbound events from the input pipeline into the proper coordinate system." A view on top gets the event first, and a gesture that starts in a view keeps sending to that view ([`index.md` L73-L80](https://fuchsia.googlesource.com/fuchsia/+/41ff300e729daa6be126fa99a87579cf87e42c25/docs/concepts/ui/scenic/index.md#L73-L80)).
Only events with a position in a view, touch and mouse, are dispatched by Scenic; keyboard and touchpad gestures use the view tree but are not dispatched by it ([`input.md` L3-L6](https://fuchsia.googlesource.com/fuchsia/+/41ff300e729daa6be126fa99a87579cf87e42c25/docs/concepts/ui/scenic/input.md#L3-L6)).

**Hit testing.** Scenic "must decide which View should receive pointer events.
    Typically, hit-testing is used to find the geometrically top most View" ([`input.md` L15-L19](https://fuchsia.googlesource.com/fuchsia/+/41ff300e729daa6be126fa99a87579cf87e42c25/docs/concepts/ui/scenic/input.md#L15-L19)).
    It tests against a snapshot of the view tree that holds, per view, its parent, children, bounding box, transform and a hit tester supplied by that subtree ([`snapshot_types.h` L45-L64](https://fuchsia.googlesource.com/fuchsia/+/41ff300e729daa6be126fa99a87579cf87e42c25/src/ui/scenic/lib/view_tree/snapshot_types.h#L45-L64), [L94-L98](https://fuchsia.googlesource.com/fuchsia/+/41ff300e729daa6be126fa99a87579cf87e42c25/src/ui/scenic/lib/view_tree/snapshot_types.h#L94-L98)).
    The result is a list of hit views "in order from geometrically closest to furthest" ([`hit_tester.h` L22-L26](https://fuchsia.googlesource.com/fuchsia/+/41ff300e729daa6be126fa99a87579cf87e42c25/src/ui/scenic/lib/input/hit_tester.h#L22-L26)).

**Hit regions.** A Flatland client declares where it can be hit with rectangles on a transform, or one infinite region.
    The front-most transform's regions win within a view, and the front-most session wins across sessions ([`flatland.fidl` L806-L848](https://fuchsia.googlesource.com/fuchsia/+/41ff300e729daa6be126fa99a87579cf87e42c25/sdk/fidl/fuchsia.ui.composition/flatland.fidl#L806-L848)).

**Gesture arbitration across processes.** When several clients are hit by one touch stream, a `GestureArena` is created for the stream with the contenders in priority order.
    It collects each client's responses and "uses these in combination with priority to decide the owner (winner) of the stream" ([`gesture_arena.h` L25-L30](https://fuchsia.googlesource.com/fuchsia/+/41ff300e729daa6be126fa99a87579cf87e42c25/src/ui/scenic/lib/input/gesture_arena.h#L25-L30)).
    Each client receives events on a `TouchSource` or `MouseSource` channel bound to its view ([`flatland.fidl` L391-L428](https://fuchsia.googlesource.com/fuchsia/+/41ff300e729daa6be126fa99a87579cf87e42c25/sdk/fidl/fuchsia.ui.composition/flatland.fidl#L391-L428)).
    Input from the hardware does not enter through Scenic: Scene Manager reads it with its input pipeline and forwards it to Scenic ([`index.md` L141-L144](https://fuchsia.googlesource.com/fuchsia/+/41ff300e729daa6be126fa99a87579cf87e42c25/docs/concepts/ui/scenic/index.md#L141-L144)), and other processes may inject pointer events through the `fuchsia.ui.pointerinjector` registry served by Scenic's input system ([`pointerinjector_registry.h` L29-L31](https://fuchsia.googlesource.com/fuchsia/+/41ff300e729daa6be126fa99a87579cf87e42c25/src/ui/scenic/lib/input/pointerinjector_registry.h#L29-L31)).

## Headless rendering

Scenic has no headless mode of its own, because it is a service that always presents to a display.
It offers two ways to read a picture back: "Scenic provides support for individual screenshots, as well as ongoing screen capture" ([`index.md` L97-L100](https://fuchsia.googlesource.com/fuchsia/+/41ff300e729daa6be126fa99a87579cf87e42c25/docs/concepts/ui/scenic/index.md#L97-L100)).
The FIDL directory for `fuchsia.ui.composition` holds `screenshot.fidl` and `screen_capture.fidl`, and the Flatland source directory holds `scene_dumper.cc` and `screen_capture2/`.
I did not read those files, so this study does not describe their behaviour.
A client can also render its own image offscreen and inspect it before it presents it, since the image is only a buffer in a collection ([`flatland.fidl` L897-L905](https://fuchsia.googlesource.com/fuchsia/+/41ff300e729daa6be126fa99a87579cf87e42c25/sdk/fidl/fuchsia.ui.composition/flatland.fidl#L897-L905)).

## Phones, embedded devices and no_std

Nothing in Scenic or Flatland builds without an operating system.
The code is C++ that uses FIDL channels, Zircon events and counters for fences, the sysmem allocator for buffers, Vulkan through Escher for the GPU and the display coordinator for scanout ([`flatland.cc` L865-L873](https://fuchsia.googlesource.com/fuchsia/+/41ff300e729daa6be126fa99a87579cf87e42c25/src/ui/scenic/lib/flatland/flatland.cc#L865-L873), [`vk_renderer.h` L194-L195](https://fuchsia.googlesource.com/fuchsia/+/41ff300e729daa6be126fa99a87579cf87e42c25/src/ui/scenic/lib/flatland/renderer/vk_renderer.h#L194-L195), [`display_compositor.h` L22](https://fuchsia.googlesource.com/fuchsia/+/41ff300e729daa6be126fa99a87579cf87e42c25/src/ui/scenic/lib/flatland/engine/display_compositor.h#L22)).
"Scenic is a client of the Vulkan graphics driver and the system Display Driver" ([`index.md` L146-L147](https://fuchsia.googlesource.com/fuchsia/+/41ff300e729daa6be126fa99a87579cf87e42c25/docs/concepts/ui/scenic/index.md#L146-L147)).

What a program can call on each layer:

| Layer | Who can reach it | Evidence |
| --- | --- | --- |
| A Flatland session | Any process. It needs FIDL, so it needs the operating system | [`flatland.fidl` L470-L471](https://fuchsia.googlesource.com/fuchsia/+/41ff300e729daa6be126fa99a87579cf87e42c25/sdk/fidl/fuchsia.ui.composition/flatland.fidl#L470-L471) |
| Shared images | A process that talks to sysmem and the allocator | [`flatland/index.md` L50-L52](https://fuchsia.googlesource.com/fuchsia/+/41ff300e729daa6be126fa99a87579cf87e42c25/docs/concepts/ui/scenic/flatland/index.md#L50-L52) |
| The display hardware | Scenic alone, through the display coordinator, which is a driver. "Fuchsia's display controller API is limited to a single connected client" | [`index.md` L47-L49](https://fuchsia.googlesource.com/fuchsia/+/41ff300e729daa6be126fa99a87579cf87e42c25/docs/concepts/ui/scenic/index.md#L47-L49) |
| The GPU | Scenic, through Vulkan and the Vulkan driver | [`vk_renderer.h` L47-L48](https://fuchsia.googlesource.com/fuchsia/+/41ff300e729daa6be126fa99a87579cf87e42c25/src/ui/scenic/lib/flatland/renderer/vk_renderer.h#L47-L48) |

For Inuit inside the Space guest, none of these services exists.
The parts of Flatland that transfer are the protocol and the data shapes, not the code: a committed snapshot of plain values, one resolved list of layers for the frame, and a frame record that says whether the frame was shown.
Inuit can keep the same three shapes in `no_std` Rust with `alloc` and fill them from an in-process client.

## What Inuit should borrow

1. The committed snapshot.
    A session writes its changes into a value-only `UberStruct` at commit, and the render thread never reads session state ([`uber_struct.h` L124-L129](https://fuchsia.googlesource.com/fuchsia/+/41ff300e729daa6be126fa99a87579cf87e42c25/src/ui/scenic/lib/flatland/uber_struct.h#L124-L129)).
    Inuit's scene can be the same kind of object: built from the element tree in one pass and then read-only until the next commit.
2. Feed-forward commands with one commit.
    Every command is queued and nothing takes effect until `Present()` ([`flatland.fidl` L468-L469](https://fuchsia.googlesource.com/fuchsia/+/41ff300e729daa6be126fa99a87579cf87e42c25/sdk/fidl/fuchsia.ui.composition/flatland.fidl#L468-L469)).
    An in-process Inuit can use the same rule so that a frame never shows half of an update.
3. Fences and credits as the pacing protocol.
    Acquire fences, release fences, present fences, present credits and the predicted next presentation times are all expressed as data that Inuit can keep for a host that has a real display, and answer immediately in a guest that has none ([`flatland.fidl` L279-L357](https://fuchsia.googlesource.com/fuchsia/+/41ff300e729daa6be126fa99a87579cf87e42c25/sdk/fidl/fuchsia.ui.composition/flatland.fidl#L279-L357), [L500-L535](https://fuchsia.googlesource.com/fuchsia/+/41ff300e729daa6be126fa99a87579cf87e42c25/sdk/fidl/fuchsia.ui.composition/flatland.fidl#L500-L535)).
4. One resolved layer list for two painters.
    The engine resolves layers once and hands the same list to the direct-to-display path or to the GPU renderer ([`engine.cc` L698-L701](https://fuchsia.googlesource.com/fuchsia/+/41ff300e729daa6be126fa99a87579cf87e42c25/src/ui/scenic/lib/flatland/engine/engine.cc#L698-L701), [`display_compositor.h` L79-L87](https://fuchsia.googlesource.com/fuchsia/+/41ff300e729daa6be126fa99a87579cf87e42c25/src/ui/scenic/lib/flatland/engine/display_compositor.h#L79-L87)).
    Inuit's software and GPU painters can share one such list, with an explicit fallback when a layer cannot be drawn.
5. Recompute only what changed.
    Global matrices, clips and opacity are rebuilt only when a transform-level change occurred ([`engine.h` L42-L44](https://fuchsia.googlesource.com/fuchsia/+/41ff300e729daa6be126fa99a87579cf87e42c25/src/ui/scenic/lib/flatland/engine/engine.h#L42-L44)).
6. A separate report that a frame was shown.
    Release and present fences are distinct, and their timing depends on whether the frame went to hardware or to the GPU ([`release_fence_manager.h` L26-L32](https://fuchsia.googlesource.com/fuchsia/+/41ff300e729daa6be126fa99a87579cf87e42c25/src/ui/scenic/lib/flatland/engine/release_fence_manager.h#L26-L32)).
    Inuit's headless clock can produce the same two signals.

## What Inuit should avoid

1. The dependency stack.
    Scenic needs Zircon, FIDL, sysmem, Vulkan and a display coordinator ([`index.md` L146-L147](https://fuchsia.googlesource.com/fuchsia/+/41ff300e729daa6be126fa99a87579cf87e42c25/docs/concepts/ui/scenic/index.md#L146-L147)).
    None of it can be reused in a `no_std` guest.
2. Two API generations kept alive together.
    `Flatland2` is composed into `Flatland`, fourteen classic methods are illegal when it is enabled, and the same `UberStruct` must serve both ([`flatland2.fidl` L259-L291](https://fuchsia.googlesource.com/fuchsia/+/41ff300e729daa6be126fa99a87579cf87e42c25/sdk/fidl/fuchsia.ui.composition/flatland2.fidl#L259-L291), [`uber_struct.h` L177-L181](https://fuchsia.googlesource.com/fuchsia/+/41ff300e729daa6be126fa99a87579cf87e42c25/src/ui/scenic/lib/flatland/uber_struct.h#L177-L181)).
    Inuit has no users yet and can choose one shape.
3. Hints that can corrupt the picture.
    Damage and visibility hints are optional, and wrong hints "may result in rendering artifacts, stale regions, or incorrect pixels" ([`flatland2.fidl` L90-L98](https://fuchsia.googlesource.com/fuchsia/+/41ff300e729daa6be126fa99a87579cf87e42c25/sdk/fidl/fuchsia.ui.composition/flatland2.fidl#L90-L98)).
    Inuit should compute damage itself and treat any client hint as a request to verify.
4. An image import state machine spread over threads.
    The design document needs separate sections for lock order, priority inheritance and cleanup on the main thread ([`image_import/DESIGN.md` L230-L289](https://fuchsia.googlesource.com/fuchsia/+/41ff300e729daa6be126fa99a87579cf87e42c25/src/ui/scenic/lib/flatland/image_import/DESIGN.md#L230-L289)).
    Inuit in a guest has one thread and one CPU painter, so it needs none of it.

## Not verified

- The behaviour of `screenshot.fidl`, `screen_capture.fidl`, `scene_dumper.cc` and `screen_capture2/`. They are listed in the tree but were not read.
- The display coordinator itself, under `src/graphics/display/`. Only Scenic's proxy to it was read, by its include and comments.
- Which products run the Flatland2 API, and whether any client other than tests enables it.
- The size of the repository. It was not cloned.

## Sources

All Fuchsia files were read at commit `41ff300e729daa6be126fa99a87579cf87e42c25` through `fuchsia.googlesource.com` on 2026-12-21.

- Commit metadata: https://fuchsia.googlesource.com/fuchsia/+/refs/heads/main?format=JSON
- `LICENSE`
- `docs/concepts/ui/scenic/index.md`, `frame_scheduling.md`, `input.md`, `flatland/index.md`
- `sdk/fidl/fuchsia.ui.composition/overview.fidl`, `flatland.fidl`, `flatland2.fidl`
- `src/ui/scenic/lib/flatland/flatland.h`, `flatland.cc`, `transform_graph.h`, `uber_struct.h`, `link_system.h`, `flatland_presenter_impl.h`
- `src/ui/scenic/lib/flatland/engine/engine.h`, `engine.cc`, `display_compositor.h`, `display_compositor.cc`, `release_fence_manager.h`
- `src/ui/scenic/lib/flatland/renderer/renderer.h`, `vk_renderer.h`, `vk_renderer.cc`
- `src/ui/scenic/lib/flatland/image_import/DESIGN.md`
- `src/ui/scenic/lib/input/input_system.h`, `hit_tester.h`, `gesture_arena.h`, `pointerinjector_registry.h`, `injector.h`
- `src/ui/scenic/lib/view_tree/snapshot_types.h`
- Directory listings of `src/ui/scenic/lib/`, `src/ui/scenic/lib/flatland/`, `src/ui/scenic/lib/display/`, `sdk/fidl/fuchsia.ui.composition/` and `sdk/fidl/fuchsia.ui.pointerinjector/`

