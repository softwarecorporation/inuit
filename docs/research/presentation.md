# From a frame to the screen

When can Inuit draw again? When did the user see the last frame? Which
buffer can Inuit overwrite? A compositor can copy the pixels and return the
buffer before the next drawing callback. A display controller can start
showing a buffer and keep reading it until the *next* flip. These are the
[Wayland release][wl] and [Linux page flip][kms] cases respectively.

## Where drawing ends

Inuit resolves the view, lays out the nodes, shapes text, prepares pictures
and writes ordered drawing records. The software or GPU backend paints those
records. Input targets the laid-out tree, not a window system's copy of the
pixels (`docs/design/architecture.md:130-176`). The headless path can stop at
a PNG, tree and replay result. Space can give painted pixels to a guest
device (`docs/design/architecture.md:111-128,180-183`).

**Proposed host duties.** On a pacing signal, collect pending input and
changes. If a redraw is due, obtain a writable target at the current pixel
size. Paint, then either finish the writes or give the consumer a dependency
to wait on. Submit the image and keep its identity separate from the frame
number. Track the outcome of the submission independently of permission to
write that image again. The [X11 skip case][x] and [Vulkan acquisition
rules][vk] below explain why.

## Linux without a compositor: DRM and KMS

Consider a single active display controller (CRTC) scanning out A. Submit
an atomic update that points its plane at framebuffer B. If supported, the
plane's `IN_FENCE_FD` tells the kernel which rendering work must finish
before B can be shown. `OUT_FENCE_PTR` returns a fence for the CRTC. Getting
the file descriptor and having the fence signal are separate steps.
[Kernel KMS documentation, “Explicit Fencing Properties”][kms]

For a synchronized flip, the requested completion event carries the count
and time of the vertical blank just before the first scan of B. The event
and output fence correspond to `flip_done`. This retires **A**, not B,
assuming no other reader of A. Events are per CRTC. Drivers can emulate
vertical blank events, so the timestamp need not be a hardware measurement.
[KMS, `drm_crtc_state.event`, `drm_crtc_commit.flip_done`, `page_flip` and
“Vertical Blanking”][kms]

**Proposal:** start with one pending flip per output. Use its completion to
pace the next update. On a failed commit keep A current and do not wait for
a successful flip of B.

## Linux with a window system

### Wayland

Attach a buffer and commit the surface. A `wl_surface.frame` request takes
effect at commit and gives a one-shot hint to draw again. A hidden surface
may get no callback. In the ordinary single-surface protocol, wait for
`wl_buffer.release` before reusing committed storage. A compositor that
copies the pixels can release it before the frame callback. For a buffer
shared across surfaces, use per-commit release tracking instead.
[Wayland core, `attach`, `frame`, `release` and `get_release`][wl]

When available, `wp_presentation.feedback` associates an outcome with one
commit: `discarded` or `presented`. The latter estimates first light on the
main output in the announced `clock_id` domain. Its flags distinguish a
hardware clock and hardware completion from estimates. The frame callback
uses milliseconds with an unspecified origin.
[Presentation time][wp] and [Wayland core][wl]

### X11 Present

`PresentNotifyMSC` requests a wake-up at a frame count. `PresentPixmap`
targets a count and can wait on a producer fence. Match `PresentCompleteNotify`
by serial and kind: a timing notification alone says nothing about a pixmap.
For pixmaps, check the mode before using the reported system time (UST) and
frame count (MSC). `Skip` means a later request superseded this one. `Copy`
can leave the source idle immediately, while `Flip` keeps it in use.
These are X server outcomes for the target window. [X Present protocol,
requests and events][x]

For ordinary `PresentPixmap`, wait for the idle fence if supplied, otherwise
use `PresentIdleNotify`. Neither necessarily proves GPU idleness.
`PresentPixmapSynced` instead supplies acquire and release timeline points.
The release point ends server access for that request, even if the server
skipped the image without waiting for the producer. [X Present protocol,
`PresentIdleNotify` and `PresentPixmapSynced`][x]

## Apple: Metal and Core Animation

A display link's [target timestamp](https://developer.apple.com/documentation/quartzcore/cadisplaylink/targettimestamp)
is for the next frame. A `CAMetalLayer` owns a pool of drawable textures.
[Calling `nextDrawable()`](https://developer.apple.com/documentation/quartzcore/cametallayer/nextdrawable())
can wait or return `nil`. Obtain another drawable from the pool rather than
assuming that a previously submitted texture is available.

Inuit already restores the pending tap and redraw flag if acquisition fails.
It encodes the draw, calls `presentDrawable`, commits and returns the command
buffer. On resize it waits for previous GPU work before changing the size
(`crates/inuit-window/src/lib.rs:238-272`, `crates/inuit-gpu/src/metal.rs:277-289`).
For display evidence, Metal offers a [presented handler](https://developer.apple.com/documentation/metal/mtldrawable/addpresentedhandler(_:))
and [presentedTime](https://developer.apple.com/documentation/metal/mtldrawable/presentedtime),
in host seconds. Zero means not yet presented or dropped. A resize wait
does not supply that measurement.

## Windows: DirectComposition and DXGI

DirectComposition can [attach a DXGI swap chain to a visual][visual].
[`Commit`][commit] submits a device's visual changes as one transaction.
DXGI [`Present`][present] queues images. In the flip model a zero sync
interval can let a newer image displace a queued one. Neither call counts
visible frames.

* **Pacing:** for a swap chain created with the frame-latency waitable flag,
  [wait on its handle][latency] before rendering, including the first frame.
* **Display evidence:** [frame statistics][stats] give presentation and
  refresh counts, which can differ from call counts. [GetFrameStatistics][getstats]
  has restrictions, including unreliable results in many multi-monitor setups.
* **Reuse:** in [Microsoft's D3D12 example][d3d], DXGI identifies the current
  back buffer and a GPU fence protects resources used by earlier commands.
  The pacing handle is not a per-resource GPU fence.

This is a comparison, not a proposed switch to Direct3D. Inuit's design
calls for Vulkan on Windows, Linux and Android (`docs/design/architecture.md:99-109`).

## Android: Choreographer and SurfaceFlinger

From API level 33, [native Choreographer][choreo] supplies candidate frame
timelines with deadlines and expected presentation times. An app can choose
a timeline it expects to meet. That choice predicts a future display time.

The [BufferQueue producer][bq] dequeues, fills and queues a buffer. The
consumer acquires and later releases it. [SurfaceFlinger][sf] collects
buffers for visible layers and consults Hardware Composer about composition.
At that boundary the [Android synchronization framework][sync] distinguishes:

* An **acquire fence** protects the producer's writes before the consumer reads.
* A **present fence** refers to the whole frame appearing on a physical display.
* A **release fence** protects the previous layer buffer. Even after getting
  that buffer back, the producer must respect the fence before overwriting it.

## What a Vulkan renderer can observe

**Proposal:** when Vulkan owns the swapchain, use its contract rather than
assuming the host receives the underlying native events described above.
Acquire an image with `vkAcquireNextImageKHR`, wait on acquisition before
drawing, then signal a semaphore for `vkQueuePresentKHR` to wait on.
Index that semaphore by **image**, not by CPU frame slot. Reacquiring the
same image and waiting on acquisition covers the previous present's wait.
A render submit fence alone does not. [Khronos, “Swapchain Semaphore Reuse”][vk]

Where `VK_GOOGLE_display_timing` is available, [past presentation timing][timing]
ties an application `presentID` to `actualPresentTime`. **Proposal:** keep
display time unknown without equivalent feedback. Do not substitute the
return time of a queue call, a predicted deadline or a buffer release.

## Inuit takeaways and milestones

Proposed checks against `docs/design/architecture.md:178-205`:

* **1, 2 and 5:** keep headless and guest rendering independent of a display
  clock. On Mac compare the target time with the drawable's reported time.
* **3 and 4:** test A-to-B flips, early release, skipped frames and delayed
  release. Assert that no writer starts while another consumer still reads.
* **6 and 7:** replay scrolling under backpressure. Count submitted, shown,
  discarded and unknown frames separately. Reuse unchanged drawing records
  without assuming the next acquired image contains the previous picture.

[kms]: https://docs.kernel.org/gpu/drm-kms.html
[wl]: https://wayland.freedesktop.org/docs/html/apa.html
[wp]: https://wayland.app/protocols/presentation-time
[x]: https://sources.debian.org/data/main/x/xorgproto/2024.1-1/presentproto.txt
[visual]: https://learn.microsoft.com/en-us/windows/win32/api/dcomp/nf-dcomp-idcompositionvisual-setcontent
[commit]: https://learn.microsoft.com/en-us/windows/win32/api/dcomp/nf-dcomp-idcompositiondevice-commit
[present]: https://learn.microsoft.com/en-us/windows/win32/api/dxgi/nf-dxgi-idxgiswapchain-present
[latency]: https://learn.microsoft.com/en-us/windows/win32/api/dxgi1_3/nf-dxgi1_3-idxgiswapchain2-getframelatencywaitableobject
[stats]: https://learn.microsoft.com/en-us/windows/win32/api/dxgi/ns-dxgi-dxgi_frame_statistics
[getstats]: https://learn.microsoft.com/en-us/windows/win32/api/dxgi/nf-dxgi-idxgiswapchain-getframestatistics
[d3d]: https://learn.microsoft.com/en-us/windows/win32/direct3d12/creating-a-basic-direct3d-12-component
[choreo]: https://developer.android.com/ndk/reference/group/choreographer
[bq]: https://source.android.com/docs/core/graphics/arch-bq-gralloc
[sf]: https://source.android.com/docs/core/graphics/surfaceflinger-windowmanager
[sync]: https://source.android.com/docs/core/graphics/sync
[vk]: https://docs.vulkan.org/guide/latest/swapchain_semaphore_reuse.html
[timing]: https://docs.vulkan.org/refpages/latest/refpages/source/VkPastPresentationTimingGOOGLE.html
