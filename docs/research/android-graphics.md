# Android graphics: one window, one producer and one editor

How little Android does Rover need to show an Inuit screen and edit a field?
Start with a `Surface` from the app, a Vulkan swapchain and a connection to
the system input method. Keep layout, drawing and the editable text in Rust.
The surprising part is where to change the renderer. Inuit's Vulkan painter
writes **a buffer**, not an image. The first phone backend can copy those
pixels on the GPU without mapping the result for the CPU or allocating an
Android hardware buffer itself (`crates/inuit-gpu/src/vulkan.rs:218–225,248–259,328–352`,
[Vulkan copy][copy], [window system integration][wsi]).

## Facts and scope

I read the local files at `07d5830ac87a705f328c4339c7b287ebdec5d0bb`.
All local line numbers refer to that revision. I fetched the linked Android,
AOSP and Khronos pages on **2026-12-21**, stripped the HTML and read the
relevant descriptions, signatures, availability notes and validity rules.
That date applies to every external link below. These are published contracts,
not a pinned driver or a trace. The paths for Inuit are proposals.

| Question | Evidence |
| --- | --- |
| How mature is the native path? | Android supplies `libvulkan` from API 24. Enumeration can still return zero physical devices. The loader is not a hardware test. [NDK stable APIs][apis] |
| Which additions need later systems? | Hardware buffers start at 26. Buffer support queries, native surface transactions, native font matching and the 64-bit frame callback are available at 29. Java run shaping is available at 31, native frame timelines at 33 and per-buffer transaction release callbacks at 36. [Buffers][ahb], [transactions][activity], [fonts][font], [shaping][shape], [Choreographer][clock] |
| What license applies? | AOSP prefers Apache-2.0 for user space, with exceptions. Kernel patches use GPLv2. That is not a license for every driver or font. This proposal calls system interfaces and imports no implementation or font. Check each bundled dependency separately against `AGENTS.md:14`. [AOSP licensing][license] |
| What exists in Inuit? | The host has offscreen Vulkan and an AppKit window. The five guest crates use caller memory. Android is planned (`docs/design/architecture.md:9–25,182,346–350`). |

## Drawing: from a window to the first present

The [Linux display design](../design/linux-display.md) starts with host copies
and separates display permission from rendering (`docs/design/linux-display.md:3–19`).
Keep the separation. On Android the app is a producer for a window. It need
not run a compositor, open a display device or negotiate a Linux scanout
plane. The system collects visible layers and asks Hardware Composer how to
combine them. SurfaceFlinger draws the layers assigned to client composition
and can keep the previous buffer when there is no new one. [SurfaceFlinger][sf]

### Keep the window alive only while it is usable

An existing app can hand Rust a `Surface` through JNI. `ANativeWindow_fromSurface`
acquires a reference. Balance it with `ANativeWindow_release`. A native activity
instead supplies the window in `onNativeWindowCreated`. Treat that argument as
borrowed. The activity callbacks run on the main thread. In **both** paths,
stop the drawing thread's use of the window before returning from the destruction
callback. A reference count is not permission to keep drawing. [JNI window
functions][activity], [native callbacks][callbacks], [SurfaceHolder.Callback][holder]

Give each attachment a generation number. On detach, invalidate the generation,
stop new work and wait for the worker to acknowledge teardown. A pending clock
callback must still have valid callback storage but must reject the old
generation. Use bounded acquisition waits so the worker can see the stop
request even when the consumer stops returning images. This is a proposed
response to the callback contract and [Vulkan acquisition rules][wsi].

### The shortest path for this compute shader

1. **Create the surface.** Enable `VK_KHR_surface` and `VK_KHR_android_surface`
   on the instance. Pass the window in `VkAndroidSurfaceCreateInfoKHR` to
   `vkCreateAndroidSurfaceKHR`. Vulkan holds its own window reference until
   `vkDestroySurfaceKHR`. While the surface exists, another surface or producer
   cannot connect to that window. [Android surfaces][wsi]
2. **Choose the device.** Require `VK_KHR_swapchain` and enable it at device
   creation. Keep one compute queue. On Android every physical device and queue
   family must support presentation to native windows. Shared host code can
   still call `vkGetPhysicalDeviceSurfaceSupportKHR`. The current constructor
   selects for compute and does not request these window extensions
   (`crates/inuit-gpu/src/vulkan.rs:106–151`, [surface support][wsi]).
3. **Negotiate before allocating.** Query surface capabilities, formats with
   color spaces and present modes. Choose FIFO, a supported composite alpha,
   transform and image count within the limits. Match `currentExtent` for a
   pixel-for-pixel target. Android scales mismatched extents, so a resize can
   matter even without a failed present. Suspend at zero size. Require
   `TRANSFER_DST` in `supportedUsageFlags` for this path. Create the swapchain
   and enumerate its actual images with `vkGetSwapchainImagesKHR`. [Swapchains][wsi]
4. **Acquire an image.** Reuse a CPU frame slot only after its submission fence
   signals. Call `vkAcquireNextImageKHR` with a slot semaphore. On timeout or
   `NOT_READY`, keep the newest pending scene. Do not reset the slot fence and
   then skip the submission that would signal it. [Acquire and present][wsi]
5. **Copy on the GPU.** Add `TRANSFER_SRC` to the storage buffer. Dispatch the
   existing compute work. Replace the output's shader-write to host-read
   dependency with compute shader write to transfer read. Wait on acquisition
   before the first swapchain access, including its layout transition. For a
   full overwrite, discard old contents, transition to `TRANSFER_DST_OPTIMAL`,
   then `vkCmdCopyBufferToImage` from the pixel offset, not byte zero. Inuit
   puts the output after `words.len()` 32-bit words. Check the byte offset,
   alignment and extent. Transition after the transfer write to `PRESENT_SRC_KHR`.
   This removes the output readback, not the input upload or the GPU copy
   (`crates/inuit-gpu/src/vulkan.rs:63–64,248–259,328–352`, [copy][copy],
   [synchronization][barriers], [presentation][wsi]).
6. **Present by image index.** Signal a binary semaphore belonging to that
   image. Pass it to `vkQueuePresentKHR`. The previous present's wait is safe
   to reuse after reacquiring **that image and waiting on acquisition**.
   The slot fence only covers the submit. With two slots and acquired indices
   `2, 0, 1`, the third submit reuses slot zero but must signal image one's
   semaphore, not image two's. [Khronos semaphore reuse][reuse]

The copy needs matching bytes. The shader packs B, G, R and an opaque high
byte on its blend path (`crates/inuit-gpu/src/paint.comp:23–30`), and the
readback contract is BGRX (`crates/inuit-gpu/src/vulkan.rs:218`). Do not infer
alpha from X. For an RGBA target, change the final packing, including clear
pixels, and verify the color space. If transfer use or a compatible format is
missing, use a conversion pass on a supported target or the software path.
Do not assume storage-image writes to a swapchain are supported. [Surface
capabilities][wsi], [buffer-to-image copy][copy]

On `VK_SUBOPTIMAL_KHR`, finish the usable frame and schedule renegotiation.
On `VK_ERROR_OUT_OF_DATE_KHR`, rebuild the chain. On `VK_ERROR_SURFACE_LOST_KHR`,
recheck the window and rebuild the surface as well. Retire old resources only
after their last uses. Where swapchain maintenance is enabled, present fences
can cover presentation resources. Without it, ordinary image reacquisition
does not solve retirement of a chain that will never be acquired again.
Treat that teardown path as a device-test requirement, not as a property of a
render fence. Destroy the chain before the surface. [Vulkan WSI][wsi],
[Khronos reuse and teardown][reuse]

### Software is a different producer

For a device without Vulkan, or after disconnecting Vulkan, use
`ANativeWindow_setBuffersGeometry` for a supported format, `ANativeWindow_lock`,
then `ANativeWindow_unlockAndPost` after a successful lock. Check the returned
format and dimensions. For four-byte pixels at width 101 and stride 112, the
next row starts 448 bytes later, not 404. Copy or convert only the visible
pixels from `inuit-soft`, with checked row arithmetic. Do not lock a window
still connected to Vulkan. [Native window][window], [stride in pixels][stride],
[producer exclusion][wsi], `docs/design/architecture.md:15–19`

## Allocation: when the app really needs a separate layer

BufferQueue allocates on demand through gralloc. A producer dequeues a buffer,
writes and queues it. The consumer acquires and releases it. Width, height,
format and intended uses affect allocation. Sharing a handle shares storage,
not a promise about linear pixels or a guarantee of hardware overlay. With
the swapchain above, leave that negotiation to Android. [BufferQueue and
gralloc][bq], [hardware buffers][ahb], [composition][sf]

Consider a separate layer only for content with a genuinely independent
producer, such as video. Create a child with `ASurfaceControl_createFromWindow`.
An `ASurfaceTransaction` can change its geometry and buffer atomically. This
is a tree of displayed surfaces, not the tree of fields, clips and hit targets.
Keep those in Inuit (`docs/design/architecture.md:15–19,88–102`,
`docs/design/comparison.md:53–60`, [surface controls][activity]).

For an app-owned layer buffer, the choices are different:

- Fill `AHardwareBuffer_Desc` with the size, format, one layer and the union
  of real uses. For explicit `ASurfaceTransaction_setBuffer`, include
  `AHARDWAREBUFFER_USAGE_COMPOSER_OVERLAY` and `GPU_SAMPLED_IMAGE` (same
  prefix). The latter is required because the system may composite on the GPU.
  Add `GPU_FRAMEBUFFER` for attachment rendering, not merely because a GPU
  exists. Add `CPU_WRITE_OFTEN` for frequent CPU writes. [Usage flags][ahb],
  [setBuffer requirements][activity]
- Check `AHardwareBuffer_isSupported` where available. Success does not reserve
  memory. Handle `AHardwareBuffer_allocate` failure and release owned references
  with `AHardwareBuffer_release`. Allocation ignores input stride. Inspect the
  returned description. For CPU access, lock with compatible CPU flags only,
  respect the incoming fence and unlock. A null fence output blocks until
  complete. Otherwise close the returned valid descriptor or transfer it to
  the consumer. [Description][desc], [allocation and locking][ahb]
- A Vulkan import is a separate feature. Check
  `VK_ANDROID_external_memory_android_hardware_buffer`, query
  `vkGetAndroidHardwareBufferPropertiesANDROID`, check format, usage, memory
  type bits and allocation size, and use `VkImportAndroidHardwareBufferInfoANDROID`
  on the allocation. Importing memory does not order producer and consumer.
  [Vulkan memory import][memory], [Android fences][sync]

**Which buffer becomes writable?** Suppose a transaction replaces A with B.
Pass B's acquire fence to `ASurfaceTransaction_setBuffer` (`-1` if ready).
Android owns the passed descriptor. Apply the transaction. `OnCommit` means
ready for presentation. In `OnComplete`, `getPreviousReleaseFenceFd` concerns
**A**. Wait for a valid fence and close it. Here `-1` means already released.
Account for every surface reference before reusing A. With API 36,
`setBufferWithRelease` associates the callback directly with its buffer, but
its fence can still be pending. By contrast, `getPresentFenceFd` returning
`-1` can mean unsupported. That is no evidence that B appeared. [Transaction
statistics and ownership][activity], [physical display fences][sync]

## Pacing: a callback is permission to start

The [presentation study](presentation.md#android-choreographer-and-surfaceflinger)
separates scheduling, release and display (`docs/research/presentation.md:121–150`).
In [Android's VSync model](https://source.android.com/docs/core/graphics/implement-vsync),
SurfaceFlinger requests hardware VSync events from Hardware Composer to
synchronize with the display. It can stop those events once synchronized
and request them again on drift. The app and SurfaceFlinger can wake at
different offsets in the same period. An app may therefore be processing
input while SurfaceFlinger composes an earlier buffer.

For a live screen, keep one outstanding callback on the `ALooper` thread.
`AChoreographer_postFrameCallback64` and `AChoreographer_postVsyncCallback`
are one-shot. Repost for motion, a pending scene or a new invalidation. Let
idle screens sleep and wake them on data changes as well as touch
(`docs/design/architecture.md:55–60`, [native Choreographer][clock]).

At API 33, start with the preferred timeline. Copy out its deadline, expected
presentation time and vsync ID. If the estimated finish is at 12 ms and the
first deadline is at 10 ms, consider a later candidate with a deadline at
18 ms. Sample motion at that candidate's **expected display time**, not at
18 ms. These are illustrative times on one clock. For an explicit transaction,
send its ID with `ASurfaceTransaction_setFrameTimeline`. Do not manufacture a
transaction for the swapchain. Where `VK_GOOGLE_display_timing` is available,
match `presentID` to `actualPresentTime` in past timing records. Otherwise
record display time as unknown. [Timelines][clock], [transaction ID][activity],
[Vulkan timing][timing], `docs/design/comparison.md:69–73`

## Input: a pointer is not an editor

### Native activity or an existing app

For a native activity, attach the queue from `onInputQueueCreated` to a
looper with `AInputQueue_attachLooper`. Drain `AInputQueue_getEvent` while
successful. If `AInputQueue_preDispatchEvent` returns nonzero for a key,
abandon that delivery **without finishing it**. The input method can consume
it or the queue can deliver it again. Otherwise copy the needed values,
dispatch and call `AInputQueue_finishEvent` once with the handled result.
Detach the looper and stop readers on `onInputQueueDestroyed`.
[Native callbacks][callbacks], [NDK input queue][input]

An app already receiving `MotionEvent` can forward the same values through
JNI instead. Choose one delivery path per gesture. Mask the action, extract
the changed index on pointer down or up, then use `AMotionEvent_getPointerId`
to track contacts. If index zero lifts, the contact formerly at index one
can move to zero. Replay historical motion before current samples. Transform
local X and Y to the same device pixels used for drawing. On `ACTION_CANCEL`,
drop capture and do not synthesize a tap. [MotionEvent][motion], [native
accessors][input], `docs/design/architecture.md:88–96`

### Showing the keyboard does not deliver composed text

`ANativeActivity_showSoftInput` posts a request to the main thread. In an
existing app, request editor focus and wait for window focus before calling
`InputMethodManager.showSoftInput`. Android can ignore an early request.
Neither call supplies the editable text. The app's focused endpoint reports
`onCheckIsTextEditor` and returns an `InputConnection` from
`onCreateInputConnection`. Fill `EditorInfo` with the current input type and
selection, not the selection at the last paint. [Native show request][activity],
[keyboard visibility][show], [View][view], [EditorInfo][editor]

The [text study](text-input.md#proposed-inuit-contract) proposes one logical
revision with independent selection and composition (`docs/research/text-input.md:138–178`).
For Android, bind a connection to a field and focus generation. Answer
surrounding-text queries from the same revision that edits change, including
within a batch. Reject a stale connection after focus moves. On an external
replacement that invalidates the editor state, restart input. Report selection
and composing bounds with `updateSelection` after the outer batch ends, and
requested caret geometry with `updateCursorAnchorInfo` after layout.
[Connection methods][connection], [InputMethodManager][imm]

One proposed replay exercises a mark away from the selection. Offsets below
are UTF-16 code units, ranges are half open. The expected changes follow the
[InputConnection contract][connection].

| Call | Visible text | Mark | Selection |
| --- | --- | --- | --- |
| Begin with the caret after `B` | `A😀B` | none | 4 |
| `setComposingRegion(3, 1)` | `A😀B` | `[1,3)` | 4 |
| `setComposingText("に", 1)` | `AにB` | `[1,2)` | 2 |
| `setComposingText("日本", 0)` | `A日本B` | `[1,3)` | 1 |
| `finishComposingText()` | `A日本B` | none | 1 |

Repeat the last step with `commitText("日", 1)` instead. Expect `A日B`, no
mark and caret 2. Finishing preserves text. Committing replaces it. In the
initial string, the emoji covers UTF-8 bytes `[1,5)`. Test deletion before
offset 3 with two Java code units and separately with one code point. Do not
split a surrogate pair or count glyphs as characters. [Deletion and cursor
rules][connection], `docs/research/text-input.md:156–178`

## Fonts, shaping and layout

`AFontMatcher_match` takes nonempty UTF-16 text and a family name. Set style
and locales, ask for the matched run length, and advance through fallback
runs. Preserve the file path, collection index and variation axes before
`AFont_close`. Check for failure or no progress. A match identifies a face,
not glyph positions. Use a bundled, licensed face for repeatable fixtures.
[Native fonts][font], `AGENTS.md:14`, `docs/design/architecture.md:16,346–350`

For a platform shaping comparison, `TextRunShaper.shapeTextRun` takes a run,
surrounding context, direction, offsets and `Paint`. `PositionedGlyphs` exposes
glyph IDs, positions, per-glyph fonts and total advance. Its listed accessors
do not give a source cluster for each glyph. Do not infer caret positions by
zipping glyphs with UTF-16 units. Test an Arabic joining boundary and a
ligature against the shared shaper, retaining source spans for hit testing,
wrapping, preedit decoration and candidate placement. Android can supply font
services without drawing an Inuit element or deciding its rectangle.
[Run shaping][shape], [positioned glyphs][glyphs],
`docs/research/text-input.md:169–178`, `docs/design/architecture.md:15–19,358–361`

## Packaging and the boundary with Space

For Rover, prefer the existing Java or Kotlin app as the owner of focus,
surface callbacks and the system editor protocol. Keep Inuit Rust-only. The
app supplies the endpoint, not a toolkit painter or an `EditText` per field.
Use a Rust JNI entry layer over a plain C phone interface with opaque handles,
explicit lengths, status results and a detach operation. Never send a
thread-local `JNIEnv` to the render worker. A native activity can instead
own window, clock and queue callbacks, but a show request alone does not
implement `InputConnection`. [JNI guidance][jni], [native activity][activity],
[View][view], `AGENTS.md:9–15`, `docs/design/architecture.md:346–350`

Build one shared library per supported Android ABI. For example, inspect the
APK for `lib/arm64-v8a/libinuit.so` and `lib/x86_64/libinuit.so` for an Arm
phone and an x86-64 emulator respectively. The host calls
`System.loadLibrary("inuit")`. Test loading each split, not just linking on
the development machine. Decide the minimum API separately from the CPU ABI.
Resolve optional newer native symbols at runtime on older targets and gate
managed calls too. [ABI packaging][abis], [JNI loading][jni], [NDK API
availability][apis]

Budget the host's swapchain, per-image semaphores, in-flight storage buffers,
font data and editor snapshots separately. Bound the number of retired
generations. On allocation failure, preserve the last complete scene and
report the error. Space can replay the scene and logical edits, not an Android
shared object, font path, window, looper, fence descriptor or JNI reference.
Keep scratch, retained text and pixels in caller-owned storage with explicit
capacity failures and no global allocator or unwind (`AGENTS.md:11–16`,
`docs/design/architecture.md:9–25,351–357`, [buffer allocation][ahb]).

## Headless checks and limits

These are proposed checks, not results (`AGENTS.md:16`,
`docs/design/architecture.md:330–364`).

- Replay the same template and fixed font to PNG, tree and event lines.
  Compare software and offscreen Vulkan using red and blue corners, an empty
  background and the padded row above. Fail a tiny text arena without changing
  the published revision. Replay pointer reindexing, cancellation and both
  endings of the editor trace.
- Drive a fake clock and image sequence through timeout, resize and detach.
  Check that no skipped submit strands a fence, no stale callback paints and
  replacing A with B never frees B. Leave absent display timing absent.
- On Android, separately check library loading, rotation, suspend and resume,
  loss of the surface during acquisition, actual fence retirement, a real
  composing keyboard, font fallback and devices with no Vulkan support.
  Headless parity cannot establish any of those device outcomes.

I did not build, run, package or profile Inuit, inspect vendor gralloc layouts,
test an IME or verify any device's extensions, timing, font coverage or memory
limits.

[apis]: https://developer.android.com/ndk/guides/stable_apis
[license]: https://source.android.com/docs/setup/about/licenses
[activity]: https://developer.android.com/ndk/reference/group/native-activity
[callbacks]: https://developer.android.com/ndk/reference/struct/a-native-activity-callbacks
[holder]: https://developer.android.com/reference/android/view/SurfaceHolder.Callback
[window]: https://developer.android.com/ndk/reference/group/a-native-window
[stride]: https://developer.android.com/ndk/reference/struct/a-native-window-buffer
[wsi]: https://docs.vulkan.org/spec/latest/chapters/VK_KHR_surface/wsi.html
[copy]: https://docs.vulkan.org/refpages/latest/refpages/source/vkCmdCopyBufferToImage.html
[barriers]: https://docs.vulkan.org/spec/latest/chapters/synchronization.html
[reuse]: https://docs.vulkan.org/guide/latest/swapchain_semaphore_reuse.html
[timing]: https://docs.vulkan.org/refpages/latest/refpages/source/VkPastPresentationTimingGOOGLE.html
[memory]: https://docs.vulkan.org/spec/latest/chapters/memory.html
[bq]: https://source.android.com/docs/core/graphics/arch-bq-gralloc
[sf]: https://source.android.com/docs/core/graphics/surfaceflinger-windowmanager
[sync]: https://source.android.com/docs/core/graphics/sync
[ahb]: https://developer.android.com/ndk/reference/group/a-hardware-buffer
[desc]: https://developer.android.com/ndk/reference/struct/a-hardware-buffer-desc
[clock]: https://developer.android.com/ndk/reference/group/choreographer
[input]: https://developer.android.com/ndk/reference/group/input
[motion]: https://developer.android.com/reference/android/view/MotionEvent
[show]: https://developer.android.com/training/keyboard-input/visibility
[view]: https://developer.android.com/reference/android/view/View
[editor]: https://developer.android.com/reference/android/view/inputmethod/EditorInfo
[connection]: https://developer.android.com/reference/android/view/inputmethod/InputConnection
[imm]: https://developer.android.com/reference/android/view/inputmethod/InputMethodManager
[font]: https://developer.android.com/ndk/reference/group/font
[shape]: https://developer.android.com/reference/android/graphics/text/TextRunShaper
[glyphs]: https://developer.android.com/reference/android/graphics/text/PositionedGlyphs
[jni]: https://developer.android.com/training/articles/perf-jni
[abis]: https://developer.android.com/ndk/guides/abis

## What Inuit should borrow, ranked

The numbers refer to the [milestones](../design/architecture.md#the-milestones)
(`docs/design/architecture.md:328–364`).

1. **3 and 4: give the compute painter an on-device destination.** Keep
   readback for tests. Copy compatible output straight to the acquired image
   and track the present wait by image. [Copy][copy], [reuse][reuse]
2. **4 and 6: expose one editor revision.** Bind focus, UTF-16 queries,
   composition and caret geometry to it. Test both commit and finish.
   [InputConnection][connection], [glyph positions][glyphs]
3. **1, 5 and 7: make timing and storage explicit inputs.** Replay late
   deadlines and short buffers without a phone. Keep system allocation on
   the host. [Choreographer][clock], [allocation][ahb], `AGENTS.md:12–16`

## What Inuit should avoid, ranked

1. **4 and 7: never use a tick or commit as a release.** Wait for the right
   image or previous layer buffer. Keep display evidence separate.
   [Transaction statistics][activity], [Vulkan timing][timing]
2. **3, 4 and 5: do not put a hardware buffer on every element.** Use one
   window producer first. Keep Android handles out of the guest records.
   [Window ownership][wsi], `docs/design/architecture.md:9–19`
3. **4 and 6: do not turn keyboard visibility or font matching into text.**
   Require an editor connection and a mapping from shaped runs to logical
   text. [Keyboard focus][show], [native matching][font], [run shaping][shape]
