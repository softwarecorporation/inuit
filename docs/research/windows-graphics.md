# Windows graphics: from an Inuit scene to a window

What has to change to put the Vulkan picture on a Windows desktop? Today the
shader writes a buffer, the host waits for the queue, and Rust returns a
picture in memory. A window needs an image that the presentation engine can
read. The first thing to change is the destination of the pixels, not the
language of the scene or the graphics API (`docs/design/architecture.md:184–196`,
`crates/inuit-gpu/src/vulkan.rs:215–230,328–349`).

This follows the Windows cases in [presentation](presentation.md#where-drawing-ends)
and [text input](text-input.md#windows) through one window, one field and
one missed frame. The proposed host uses Win32 and Vulkan. Direct3D 12 and
the two Windows composition APIs are comparisons, not additional stages of
that path (`docs/design/architecture.md:328–345`).

## Facts and limits

| Item | Evidence |
| --- | --- |
| Reading | On **2026-12-21** I read the linked Microsoft Learn articles, API declarations, remarks and sample excerpts, Khronos reference pages and guide, and Rust crate documentation and manifest as text with `curl`. This date applies to every external URL below. Local line numbers refer to Inuit `07d5830ac87a705f328c4339c7b287ebdec5d0bb`. |
| Maturity | These are shipped interfaces with different floors. [Flip sequential](https://learn.microsoft.com/en-us/windows/win32/direct3ddxgi/dxgi-flip-model) dates to Windows 8, the [waitable chain](https://learn.microsoft.com/en-us/windows/win32/api/dxgi1_3/nf-dxgi1_3-idxgiswapchain2-getframelatencywaitableobject) to 8.1, [RequestCommitAsync](https://learn.microsoft.com/en-us/uwp/api/windows.ui.composition.compositor.requestcommitasync) to Windows 10 version 1803, and the [compositor clock wait](https://learn.microsoft.com/en-us/windows/win32/api/dcomp/nf-dcomp-dcompositionwaitforcompositorclock) requires build 22000. Do not make the last one a prerequisite for a window. |
| Rust and licensing | `ash` is already MIT OR Apache-2.0. The recorded `windows-sys` is transitive (`THIRD_PARTY.md:18,104–105`). Microsoft's [`windows` crate](https://docs.rs/crate/windows/latest) offers typed Win32, COM and WinRT bindings. Its [0.62.2 manifest](https://docs.rs/crate/windows/0.62.2/source/Cargo.toml) says MIT OR Apache-2.0. That is a bindings license, not permission to redistribute Windows, fonts or drivers. Check the selected release and dependency graph before adoption (`AGENTS.md:14`). No new dependency here. |
| Not verified | I did not build or run Inuit, inspect driver internals, measure latency, test a Windows IME or screen reader, or verify redistribution rights. The Windows paths and tests below are proposals, not reports of working code. |

## What Rust can call directly

Rust can declare system entry points with [`unsafe extern "system"`](https://doc.rust-lang.org/reference/items/external-blocks.html).
For example, [`DWriteCreateFactory`](https://learn.microsoft.com/en-us/windows/win32/api/dwrite/nf-dwrite-dwritecreatefactory)
is in `Dwrite.dll` and [`D3D12CreateDevice`](https://learn.microsoft.com/en-us/windows/win32/api/d3d12/nf-d3d12-d3d12createdevice)
is in `D3D12.dll`. The latter example selects a hardware adapter or the
WARP software adapter. Once a factory returns a [COM interface pointer](https://learn.microsoft.com/en-us/windows/win32/com/interface-pointers-and-interfaces),
Rust can call its methods through the function table. Prefer generated
declarations to maintaining those tables by hand. Neither choice needs a
C++ renderer. The system components remain subject to the applicable
[Microsoft licence terms](https://www.microsoft.com/en-us/useterms).

## Drawing: keep the compute pass, change the last copy

The [Linux design](../design/linux-display.md) starts by separating a picture
from the buffers that carry it (`docs/design/linux-display.md:9–19`). For a
Windows GPU window, try a device-side copy first. Rust can call Vulkan through
`ash` as the existing renderer does (`crates/inuit-gpu/src/vulkan.rs:5,78–81`).
The proposed sequence is:

1. Let the Windows host own the window and its message loop. Pass the
   [instance and window handles](https://docs.vulkan.org/refpages/latest/refpages/source/VkWin32SurfaceCreateInfoKHR.html)
   to [`vkCreateWin32SurfaceKHR`](https://docs.vulkan.org/refpages/latest/refpages/source/vkCreateWin32SurfaceKHR.html).
   Keep dispatching messages. Khronos warns that a cross-thread `SendMessage`
   can block until the window thread responds. Do not join the rendering
   thread from a stalled message loop.
2. Select a [queue family that can present to this surface](https://docs.vulkan.org/refpages/latest/refpages/source/vkGetPhysicalDeviceSurfaceSupportKHR.html).
   Prefer one that also runs the compute pass. Query [surface limits and usage](https://docs.vulkan.org/refpages/latest/refpages/source/VkSurfaceCapabilitiesKHR.html)
   rather than assuming two images or writable storage images. Start with
   [FIFO](https://docs.vulkan.org/refpages/latest/refpages/source/VkPresentModeKHR.html),
   the required mode. It takes one pending request in order per vertical
   blank and does not tear.
3. [Acquire an image index](https://docs.vulkan.org/refpages/latest/refpages/source/vkAcquireNextImageKHR.html).
   Wait on the acquire semaphore before touching that image. The current
   buffer has only `STORAGE_BUFFER` usage (`crates/inuit-gpu/src/vulkan.rs:244–248`).
   Add transfer-source usage, make shader writes visible to transfer reads,
   and [copy the output region](https://docs.vulkan.org/refpages/latest/refpages/source/vkCmdCopyBufferToImage.html)
   only if the swapchain supports transfer destination and the pixel format,
   row layout and alpha interpretation match. BGRX does not promise an
   opacity value in X. Require opaque composition or explicitly convert.
   Keep the existing readback for comparison if the copy path is unavailable.
4. Transition to `PRESENT_SRC_KHR`, signal the image's render-finished
   semaphore and pass it to [`vkQueuePresentKHR`](https://docs.vulkan.org/refpages/latest/refpages/source/vkQueuePresentKHR.html).
   Keep command scratch by submission fence, but allocate that semaphore
   **by image index**. A submission fence alone does not prove the presentation
   engine consumed the semaphore. Reacquiring that image and waiting on its
   acquisition does ([Khronos reuse guide](https://docs.vulkan.org/guide/latest/swapchain_semaphore_reuse.html)).
5. On `OUT_OF_DATE`, stop acquiring from that generation and rebuild for
   the new extent. Track old resources separately. Even a failed
   [replacement with `oldSwapchain`](https://docs.vulkan.org/refpages/latest/refpages/source/VkSwapchainCreateInfoKHR.html)
   retires the old chain. A rejected [present](https://docs.vulkan.org/refpages/latest/refpages/source/vkQueuePresentKHR.html)
   can still enqueue semaphore waits. Do not free everything on the error
   return or resume acquiring from a retired chain.

For a machine without a GPU, have `inuit-soft` paint a host buffer. A separate
Win32 display path can copy a top-down device-independent bitmap to the
window with [`StretchDIBits`](https://learn.microsoft.com/en-us/windows/win32/api/wingdi/nf-wingdi-stretchdibits)
and negative height. Use GDI only for the final transfer. Do not mix GDI
updates with a [flip-model HWND](https://learn.microsoft.com/en-us/windows/win32/direct3ddxgi/dxgi-flip-model).
The painter remains mandatory even with no window at all (`AGENTS.md:10–13`).

## What Direct3D 12 would buy

With Direct3D 12, Rust could pass a direct command queue to DXGI's
[`CreateSwapChainForHwnd`](https://learn.microsoft.com/en-us/windows/win32/api/dxgi1_2/nf-dxgi1_2-idxgifactory2-createswapchainforhwnd).
[Microsoft's example](https://learn.microsoft.com/en-us/windows/win32/direct3d12/creating-a-basic-direct3d-12-component)
gets the current back-buffer index, transitions the resource from `PRESENT`
to `RENDER_TARGET` and back, executes commands, presents, and uses a fence
for GPU completion. That gives the application an explicit DXGI chain to
configure. A Vulkan surface instead gives us the acquire and present contract
above. Do not assume the driver exposes a DXGI handle to the Vulkan caller.
Choosing D3D12 would mean implementing another command and resource path for
the same records. Nothing in this reading demonstrates a speed advantage over
the planned Windows Vulkan path (`docs/design/architecture.md:182–196,342–345`).

### What a flip saves and what Present can cost

In the [bitblt model](https://learn.microsoft.com/en-us/windows/win32/direct3ddxgi/dxgi-flip-model),
each present copies the back buffer into a redirection surface. Flip shares
the buffers with Desktop Window Manager (DWM), which can compose from them.
For a 3840 × 2160 picture at four bytes per pixel, one full copy moves
33,177,600 bytes of payload, or about 1.99 GB/s at 60 copies per second,
before counting both reads and writes. That is arithmetic, not measured
traffic. Flip does not remove Inuit's own readback or a cross-adapter transfer.

[Microsoft's flip guidance](https://learn.microsoft.com/en-us/windows/win32/direct3ddxgi/for-best-performance--use-dxgi-flip-model)
requires at least two buffers. A covering window with matching dimensions,
hardware scaling or an available overlay plane may qualify for DirectFlip.
Independent Flip can then let DWM sleep. Overlapping content can bring
composition back. The first GPU write can stall on buffer availability,
and a hybrid laptop may move the picture between GPUs. Delay that write
until other work is ready. Measure the wait, draw, copy and CPU time inside
[`Present`](https://learn.microsoft.com/en-us/windows/win32/api/dxgi/nf-dxgi-idxgiswapchain-present)
separately. The latter can include waiting for the message thread.

For a fully repainted HWND, evaluate `FLIP_DISCARD`. It permits DWM to write
into the buffers and [excludes partial presentation](https://learn.microsoft.com/en-us/windows/win32/api/dxgi/ne-dxgi-dxgi_swap_effect).
For a [composition chain](https://learn.microsoft.com/en-us/windows/win32/api/dxgi1_2/nf-dxgi1_2-idxgifactory2-createswapchainforcomposition),
the factory specifies `FLIP_SEQUENTIAL`. Even with preserved contents,
track damage since **that buffer** was painted. If A last held revision 8
and B held 9, applying only the 9-to-10 edit to A loses the 8-to-9 edit.

### A frame can be admitted and never shown

1. **Admission.** Create the chain with `FRAME_LATENCY_WAITABLE_OBJECT`.
   [`SetMaximumFrameLatency`](https://learn.microsoft.com/en-us/windows/win32/api/dxgi1_3/nf-dxgi1_3-idxgiswapchain2-setmaximumframelatency)
   limits queued frames, default one, independently of buffer count. Wait on
   [the chain's handle](https://learn.microsoft.com/en-us/windows/win32/api/dxgi1_3/nf-dxgi1_3-idxgiswapchain2-getframelatencywaitableobject)
   before drawing even the first frame. Close it when finished. On a window
   thread, [wait for input too](https://learn.microsoft.com/en-us/windows/win32/api/winuser/nf-winuser-msgwaitformultipleobjectsex).
   Drain input before taking the scene snapshot. Keep the GPU fence separate.
2. **Queue policy.** Start synchronized. In flip mode a [zero sync interval](https://learn.microsoft.com/en-us/windows/win32/api/dxgi/nf-dxgi-idxgiswapchain-present)
   can cut short the preceding frame and discard the current one if another
   is queued. Tearing is a separate opt-in. Check `DXGI_FEATURE_PRESENT_ALLOW_TEARING`
   on factory 5, create and resize with `DXGI_SWAP_CHAIN_FLAG_ALLOW_TEARING`,
   and use `DXGI_PRESENT_ALLOW_TEARING` only at interval zero in windowed
   mode, including borderless, not exclusive fullscreen
   ([variable refresh](https://learn.microsoft.com/en-us/windows/win32/direct3ddxgi/variable-refresh-rate-displays)).
3. **Evidence.** Record the submitted ID from `GetLastPresentCount`. Match
   it to `PresentCount` and `PresentRefreshCount` in [flip statistics](https://learn.microsoft.com/en-us/windows/win32/direct3ddxgi/dxgi-flip-model).
   Reset the baseline on `FRAME_STATISTICS_DISJOINT`. [Multiple monitors](https://learn.microsoft.com/en-us/windows/win32/api/dxgi/nf-dxgi-idxgiswapchain-getframestatistics)
   can make statistics unreliable. If the last sample names C and we never
   observed B, record B as unknown, not necessarily dropped. Neither return
   time nor a missing sample measures when light reached the user.

## The visual tree and the compositor clock

DirectComposition can [attach a swap chain to a visual](https://learn.microsoft.com/en-us/windows/win32/api/dcomp/nf-dcomp-idcompositionvisual-setcontent).
[`IDCompositionDevice::Commit`](https://learn.microsoft.com/en-us/windows/win32/api/dcomp/nf-dcomp-idcompositiondevice-commit)
applies pending visual mutations atomically per device. Two devices can take
effect separately. [`WaitForCommitCompletion`](https://learn.microsoft.com/en-us/windows/win32/api/dcomp/nf-dcomp-idcompositiondevice-waitforcommitcompletion)
waits for processing of the previous commit. Moving a visual and presenting
new pixels are distinct operations. Do not infer that an unrelated `Present`
joined the visual transaction.

In Windows.UI.Composition the [commit batch](https://learn.microsoft.com/en-us/uwp/api/windows.ui.composition.compositioncommitbatch)
opens implicitly between compositor updates. `GetCommitBatch` includes work
before and after the call. The cycle closes the batch automatically, and
`Completed` concerns the group's animations or effects. [`RequestCommitAsync`](https://learn.microsoft.com/en-us/uwp/api/windows.ui.composition.compositor.requestcommitasync)
attempts to start a cycle. Neither is a receipt for a particular image.

For timing, [DirectComposition statistics](https://learn.microsoft.com/en-us/windows/win32/api/dcomptypes/ns-dcomptypes-dcomposition_frame_statistics)
distinguish the last processed batch, current performance counter, its
frequency and an **estimated** next display time. A [compositor clock wait](https://learn.microsoft.com/en-us/windows/win32/api/dcomp/nf-dcomp-dcompositionwaitforcompositorclock)
wakes on a compositor signal or can time out. Use prediction for sampling
motion, not for retiring resources. Do not stack a clock wait on every
swapchain wait. Start with one surface and Inuit's own layout and hit tests.
If a compositor later animates a subtree independently, test that the caret,
pointer target and accessible bounds follow the visible transform together
(`docs/design/architecture.md:15–19,88–96`).

## Text and layout: two exits from DirectWrite

Keep the logical string and cluster map. [`GetGlyphs`](https://learn.microsoft.com/en-us/windows/win32/api/dwrite/nf-dwrite-idwritetextanalyzer-getglyphs)
returns a cluster map alongside glyph indices. For a positioned run, Rust
can compare two services without handing the element tree to a toolkit:

- **Contours.** [`IDWriteFontFace::GetGlyphRunOutline`](https://learn.microsoft.com/en-us/windows/win32/api/dwrite/nf-dwrite-idwritefontface-getglyphrunoutline)
  takes em size in device-independent pixels, indices, optional advances and
  offsets, sideways and direction flags. Implement `IDWriteGeometrySink` on
  the host to collect geometry. Feed it to an Inuit rasterization experiment
  with a bounded output buffer. Do not position the glyphs a second time.
- **Coverage.** [`CreateGlyphRunAnalysis`](https://learn.microsoft.com/en-us/windows/win32/api/dwrite/nf-dwrite-idwritefactory-createglyphrunanalysis)
  takes the run, scale, transform, rendering and measuring modes and baseline.
  Query [physical bounds](https://learn.microsoft.com/en-us/windows/win32/api/dwrite/nf-dwrite-idwriteglyphrunanalysis-getalphatexturebounds)
  for the chosen texture type. Skip empty bounds. Check width × height ×
  bytes per pixel before passing storage to [`CreateAlphaTexture`](https://learn.microsoft.com/en-us/windows/win32/api/dwrite/nf-dwrite-idwriteglyphrunanalysis-createalphatexture).
  [Aliased 1×1](https://learn.microsoft.com/en-us/windows/win32/api/dwrite/ne-dwrite-dwrite_texture_type)
  is one **binary** byte per pixel. ClearType 3×1 has three coverage bytes.
  Neither description promises a smooth single-channel mask. Do not import
  either blindly into a portable grayscale atlas.

Compare placement separately from pixel coverage. Include face, size,
positioning, scale, transform, baseline phase and rendering mode in any
host cache experiment. Keep the same font bytes and `inuit-text` masks for
cross-painter goldens (`docs/design/architecture.md:15–19,334–341`).

## Input and the element tree

**Pointer.** Route `WM_POINTERDOWN`, `WM_POINTERUPDATE` and `WM_POINTERUP`
by pointer ID. [Contact captures the
pointer implicitly](https://learn.microsoft.com/en-us/windows/win32/inputmsg/wm-pointerupdate),
whereas hover follows the window under the pointer. Make the process DPI
aware and convert screen coordinates to client pixels once, before applying
Inuit's clip and scroll offsets (`docs/design/architecture.md:88–96`). Read
[`GetPointerInfoHistory`](https://learn.microsoft.com/en-us/windows/win32/api/winuser/nf-winuser-getpointerinfohistory)
before taking the next message. The newest sample comes first and already
includes the current point. Reverse only the entries actually stored. A short
buffer can succeed and report a *larger* available count. On [capture loss](https://learn.microsoft.com/en-us/windows/win32/inputmsg/wm-pointercapturechanged)
cancel the gesture immediately. Waiting for a matching up can leave a pressed
button stuck.

**Text Services Framework.** Implement `ITextStoreACP` over the focused
field. Map Windows [`WCHAR` edits](https://learn.microsoft.com/en-us/windows/win32/api/textstor/nf-textstor-itextstoreacp-settext)
to text boundaries, not glyph ordinals. For example, after `A😀` the offset
is three [UTF-16 units](https://learn.microsoft.com/en-us/windows/win32/intl/surrogates-and-supplementary-characters)
but five UTF-8 bytes. Do not split the surrogate pair.

- [`RequestLock`](https://learn.microsoft.com/en-us/windows/win32/api/textstor/nf-textstor-itextstoreacp-requestlock)
  can call `OnLockGranted` before returning. Release Rust borrows that would
  prevent re-entry first. Distinguish the outer result from `phrSession`.
  For a deferred grant return `S_OK` with `TS_S_ASYNC` in the session result.
  Defer independent app edits and notifications during the lock request.
- Apply the service's replacement once. Do not echo `OnTextChange` for
  [`SetText`](https://learn.microsoft.com/en-us/windows/win32/api/textstor/nf-textstor-itextstoreacp-settext)
  or reinsert text when the [composition sink](https://learn.microsoft.com/en-us/windows/win32/api/msctf/nn-msctf-itfcontextownercompositionsink)
  receives end. Keep provisional decoration separate from the edit.
- Under a read lock, answer [`GetTextExt`](https://learn.microsoft.com/en-us/windows/win32/api/textstor/nf-textstor-itextstoreacp-gettextext)
  with screen bounds from the matching layout. Return `TS_E_NOLAYOUT` if
  not calculated. Notify the [store sink](https://learn.microsoft.com/en-us/windows/win32/api/textstor/nn-textstor-itextstoreacpsink)
  of layout changes even when scrolling did not edit the string.

**UI Automation.** Return a root `IRawElementProviderSimple` through
[`UiaReturnRawElementProvider` on `WM_GETOBJECT`](https://learn.microsoft.com/en-us/windows/win32/winauto/uiauto-howto-expose-serverside-uiautomation-provider).
Build a semantic fragment from keyed elements, not a child per drawing record.
Use [fragment navigation and runtime IDs](https://learn.microsoft.com/en-us/windows/win32/api/uiautomationcore/nn-uiautomationcore-irawelementproviderfragment),
[root point lookup and focus](https://learn.microsoft.com/en-us/windows/win32/api/uiautomationcore/nn-uiautomationcore-irawelementproviderfragmentroot),
and [`ITextProvider`](https://learn.microsoft.com/en-us/windows/win32/api/uiautomationcore/nn-uiautomationcore-itextprovider)
for selections, visible ranges and point-to-range lookup. Publish the new
snapshot before [raising property changes](https://learn.microsoft.com/en-us/windows/win32/api/uiautomationcoreapi/nf-uiautomationcoreapi-uiaraiseautomationpropertychangedevent).
Keep provider identity outside frame scratch. On `WM_DESTROY`, Microsoft
recommends [`UiaReturnRawElementProvider(hwnd, 0, 0, NULL)`](https://learn.microsoft.com/en-us/windows/win32/api/uiautomationcoreapi/nf-uiautomationcoreapi-uiareturnrawelementprovider)
to release references in the event map.

## Allocation, Space and headless checks

The current Vulkan path allocates a pixel vector and per-submission resources
(`crates/inuit-gpu/src/vulkan.rs:225–252`). Bound a window's in-flight slots,
old swapchain generations, pointer history and glyph storage separately.
Charge retained provider snapshots to the host. A caller-provided texture
array does not establish that DirectWrite itself makes no allocations.
Keep Windows handles, COM objects, drivers and callbacks out of the five
caller-memory crates. Space gets records, font data and normalized edits,
no global allocator or unwind, and explicit exhaustion. Phones can reuse
the edit and geometry tests, not the Windows services (`AGENTS.md:12–16`,
`docs/design/architecture.md:9–25,346–357`).

Proposed checks, in order of what they can prove:

1. **No window:** replay a drag with truncated history and capture loss,
   then compose over a supplementary character, scroll and change focus.
   Compare PNG, tree, edit log, selected range and caret rectangle. Retry
   with undersized caller buffers. Compare software with offscreen Vulkan
   on a driver host using identical masks.
2. **Fake presentation:** acquire indices 2, 0, 1, 2 with two submission slots.
   Delay the first presentation wait beyond its submission fence. Check
   that image 2's semaphore is reused on submission four, not three when
   slot 0 becomes available again. Inject a failed resize
   and missing display statistics. Neither should fabricate completion.
3. **Windows hardware:** resize and cover the window, move it between DPI
   domains, and collect separate wait, submit and display observations.
   Exercise a real IME and screen reader after scrolling the focused field.
   A PNG cannot establish presentation timing, candidate placement or COM
   lifetime. These are additional checks, not replacements for headless replay.

The rankings below use the [architecture milestones](../design/architecture.md#the-milestones)
(`docs/design/architecture.md:328–364`).

## What Inuit should borrow, ranked

1. **Milestone 3, desktop Vulkan:** separate the window image from the
   compute buffer. Test acquisition, retirement and software display first.
2. **Milestones 1, 4 and 6, replay, phones and fields:** share one range and
   geometry snapshot across edits, hit testing and accessibility. Test it
   before adapting it to each native service.
3. **Milestones 5 and 7, Space and steady frames:** budget retained data by
   its last reader. Record admission, resource completion and display separately.

## What Inuit should avoid, ranked

1. **Milestones 3 and 7:** do not count `Present`, a composition callback or
   a clock tick as a displayed frame. Do not make a second GPU backend a
   prerequisite for the first Windows window.
2. **Milestones 4 and 6:** do not derive text offsets from glyph numbers,
   edits from key counts or accessible identity from paint order.
3. **Milestones 1, 2 and 5:** do not make Windows rasterization the reference
   for software, Metal or Space. Keep host-only services out of the shared
   scene and compare like inputs across painters.
