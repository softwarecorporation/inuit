# Embedded GPUs: who draws the frame and who can display it?

On a Raspberry Pi 4, Mesa sends rendering to V3D but the kernel's VC4
driver controls the display. On a Mali-400 system, Mesa's Lima targets
OpenGL ES 2.0 and the display driver depends on the SoC. A successful
draw on either board answers only half the question. Can the display
engine read **this allocation**? [Mesa V3D][v3d] · [Mesa Lima][lima]

For Inuit, try Vulkan first, keep a copy into a display-owned buffer as
the reference path and require evidence before removing it. On an ES-only
board, try a small graphics pipeline over the same records. Without a
driver, use the processor. These are proposals under `AGENTS.md:9–16`,
not new backends. [Presentation](presentation.md) separates pacing, reuse
and display time. This study follows the allocation *before* presentation
and the consequences for a second frame when memory is scarce.

## Sources, licenses and maturity

Read on **2026-12-21**. All unversioned URLs below were read on that date.
I read source and specifications in shallow checkouts with `rg` and `sed`,
the Crepuscularity tree and files with `gh api` at the revision below,
and the linked manuals and Android source mirrors over HTTP. Local paths
refer to Inuit `07d5830ac87a705f328c4339c7b287ebdec5d0bb`. The following
short names fix the revision and directory for every `file:line` below.

| Source | What the revision establishes |
| --- | --- |
| [EGL](https://github.com/KhronosGroup/EGL-Registry/tree/aa39a34729e6d20b0b982e279c351976a5c91075/extensions), under `extensions/` | Working group approval in 2014 for GBM and 2012 for surfaceless contexts (`KHR/EGL_KHR_platform_gbm.txt:19–22`, `KHR/EGL_KHR_surfaceless_context.txt:25–29`). The Mesa platform is a separate extension. |
| [Vulkan](https://github.com/KhronosGroup/Vulkan-Docs/blob/52a587d618bb7be59f3ed023843ac813c65c2247/chapters/VK_KHR_surface/wsi.adoc), abbreviated `wsi.adoc` | Vulkan 1.4.372 specification update, CC-BY-4.0 documentation (`ChangeLog.adoc:1–17`); DRM acquisition is an extension (`appendices/VK_EXT_acquire_drm_display.adoc:5–22`). Neither is a driver license or evidence of board support. |
| [Mesa license](https://docs.mesa3d.org/license.html) and [libdrm mode code][libdrm] | Mesa core is MIT; individual files vary. The libdrm file carries a permissive notice at its head. Audit the actual shipped files separately. |
| [LVGL](https://github.com/lvgl/lvgl/tree/3c76a6f086a88e3e3afcb4dc032b2f8837d6383d/src), under `src/` | MIT (`LICENCE.txt:1–8` at root). Root `library.json:1–4` says 9.6.0; the [release API](https://api.github.com/repos/lvgl/lvgl/releases/latest) reported v9.6.1 dated December 16. The code below is the pinned development tree, not a claim about that release. |
| [Crepuscularity](https://github.com/softwarecorporation/crepuscularity/tree/e3ac4b1c414a16681cb2ed25aeb84df29298b6f3/crates/crepuscularity-lvgl), under `crates/crepuscularity-lvgl/` | ISC, version 0.1.11, depends on `crepuscularity-core` (`Cargo.toml:1–11`). This is the XML generator's license, not a license for LVGL Pro. |

No driver, library or toolkit is proposed as a dependency of the five
freestanding crates (`docs/design/architecture.md:7–24`). Nothing was built
or run on a board. The memory figures are arithmetic, not measurements.

## What Linux supplies on an SoC

1. **Access.** Keep the render file and the authorized primary card file
   distinct. A render node grants no modeset rights. Require an explicit
   session with master before changing an output; loss of a desktop socket
   is not permission. [Kernel UAPI][uapi] · [Linux host design](../design/linux-display.md#atomic-kms-without-a-compositor)
2. **Allocation.** V3D's MMU lets its driver use shared memory pages. It
   can import physically contiguous objects but does not itself allocate
   them contiguously. The kernel points to Mesa's render-only support for
   display engines that require contiguous storage. Mesa describes `kmsro`
   on the Pi. Thus even matching dimensions and FourCC cannot establish
   scanout. If necessary, try allocating on the display side and importing
   into the renderer, then fall back to copying. This is not a claim that
   every VC4 plane requires contiguous memory. [Kernel V3D][mmu] · [Mesa][v3d]
3. **Submission.** The kernel exposes atomic properties and ioctls.
   `drmModeAtomicCommit` in [libdrm's `xf86drmMode.c`][libdrm], lines
   1516–1612, duplicates and sorts a request, builds arrays and calls
   `DRM_IOCTL_MODE_ATOMIC`. The framebuffer wrapper calls `ADDFB2` at
   line 300. Rust can build those requests itself. Removing the wrapper
   does not supply Mesa's shader compiler, device driver or allocator.
   [Kernel KMS][kms] · [Mesa driver split][v3d]
4. **Acceptance.** For explicit sharing intersect the plane's `IN_FORMATS`
   with formats **and modifiers** the producer can render. Carry the actual
   layout, including per-plane offset and stride. Import the DMA-BUF on
   the display file, register the framebuffer, then test the whole atomic
   state. Never reinterpret an unknown modifier as linear. Give KMS the
   producer's sync file via `IN_FENCE_FD` or wait first. A successful test
   changes no pixels. [Buffer exchange][exchange] · [KMS][kms] ·
   `docs/design/linux-display.md:61–144`

Inuit today runs a Vulkan **compute** pipeline and returns tightly packed
BGRX after waiting and copying (`crates/inuit-gpu/src/vulkan.rs:195–228,328–349`).
The proposed first host path is a row copy into one of two dumb buffers at
the returned pitch. `Scanout` handles the flip sequence, not the card
connection (`docs/design/linux-display.md:9–20,61–99`). That path can test
a real output independently of external-memory support.

## EGL without a desktop

There are three different questions hidden in “surfaceless”.

**Where does the display connection come from?** Query client extensions
on `EGL_NO_DISPLAY`. With `EGL_MESA_platform_surfaceless`, request
`eglGetPlatformDisplay(EGL_PLATFORM_SURFACELESS_MESA, EGL_DEFAULT_DISPLAY, …)`.
Native windows and pixmaps fail on this platform. A config advertising
`EGL_PBUFFER_BIT` still permits an offscreen pixel buffer. This is a useful
test path, not a connector selection (`MESA/EGL_MESA_platform_surfaceless.txt:70–104`).

**What is current?** Initialize EGL, select a compatible ES config and
create the ES context. For ES 2, check both `EGL_KHR_surfaceless_context`
and the client `GL_OES_surfaceless_context` behavior. Use a small pbuffer
to bootstrap if necessary. With support, make the context current with
`EGL_NO_SURFACE` for both read and draw. Bind an application framebuffer,
check [completeness][fbo] and set viewport and scissor explicitly: the first
surfaceless bind starts both at zero size. Otherwise keep the pbuffer.
`KHR/EGL_KHR_surfaceless_context.txt:39–57,86–117` and
`KHR/EGL_KHR_platform_gbm.txt:165–215`.

**Who holds the buffer for scanout?** On the GBM path choose a specific
`gbm_device` for the EGL display, match `EGL_NATIVE_VISUAL_ID` and create
an EGL platform window surface over a `gbm_surface`. The “window” here
is a buffer source, not a desktop window. The Khronos sample asks only
for `GBM_BO_USE_RENDERING`; require scanout compatibility separately
(`KHR/EGL_KHR_platform_gbm.txt:73–90,165–183,219–268`).

After `eglSwapBuffers`, lock the front buffer once. Keep it locked through
KMS use. If A is current and B pending, the matching flip to B releases
**A** to `gbm_surface_release_buffer`, not B. Check for a free buffer before
another swap. A rejected commit leaves A current; retire unsubmitted B
after its producer finishes. A timeout is not a release. [Mesa `gbm.c`,
lines 728–785][gbm] · `docs/design/linux-display.md:84–99`.

For an initial correctness test, [finish GL work][finish] before handing
the result off. To overlap work on a verified path, insert an EGL native
fence after the writes it must cover, flush and duplicate its fd for KMS
(`ANDROID/EGL_ANDROID_native_fence_sync.txt:115–145,193–226`). Do not
assume a fence before a swap covers a later resolve or copy. If completion
of the actual exported buffer cannot be established, use readback instead.

### A board that exposes only GLES

Use [Lima's Mali-400/450 target][lima] as the ES 2 constraint, not as
evidence about every vendor image. If Vulkan is unavailable, try the
following before committing to a backend:

- Keep `RECT`, `BLIT` and `IMAGE` in paint order. Expand each to a quad
  on the host, pass clip and shape parameters to the fragment shader,
  sample an alpha texture for mask coverage and RGBA for pictures. Batch
  only adjacent compatible records. Compare borders, translucent overlaps
  and glyph edges against `crates/inuit-soft/src/lib.rs:135–149,170–265`.
  [ES 2 texture formats][tex]
- Query [shader precision and compiler support][precision]. If fragment
  high precision is absent, try coordinates local to the quad and test
  fractional edges far from the origin. If parity fails or a shader cannot
  be created, repaint the entire frame in software before presenting it.
- For a known top-left fixture, read [RGBA unsigned bytes][readback] from
  the framebuffer. GL returns low rows first. Correct for the chosen
  projection exactly once, exchange red and blue for BGRX and respect the
  destination stride. Test asymmetric colored corners, not a solid fill.
  Inuit's byte order is in `crates/inuit-soft/src/lib.rs:25–32`.

## Direct display through Vulkan

An alternative to exporting Vulkan storage to Inuit's KMS host is to let
Vulkan's presentation implementation own the display. Probe this separately;
the existence of a compute device proves none of the following.

1. Require `VK_KHR_surface`, `VK_KHR_display` and device swapchain support.
   Enumerate displays, or with `VK_EXT_acquire_drm_display` map a connector
   using `vkGetDrmDisplayEXT`. Lookup can return a null display and does not
   require master. `vkAcquireDrmDisplayEXT` **does** require master and a
   primary fd corresponding to the physical device. Keep it open until
   release. On a split render/display SoC, verify that correspondence rather
   than assuming it from the board name (`wsi.adoc:1325–1355,1610–1679`).
2. Query plane properties and supported displays, choose a display mode,
   check that mode's plane capabilities and create a display plane surface
   with a supported transform, alpha and extent. Query queue presentation
   support, surface capabilities, formats and present modes before creating
   the swapchain (`wsi.adoc:1686–1719,1780–1819,1835–1867,2023–2090,2245–2320,2526–2558,2886–2915,3979–4001,4333–4358,5846–5890`).
3. For ordinary swapchain images, acquire, wait on the acquisition signal
   before writing, submit rendering and queue presentation waiting on its
   completion. Reacquire before reuse. Check allowed image usage before
   choosing a transfer from Inuit's compute output. Rebuild on out-of-date;
   release the acquired display on teardown. Never run a second atomic
   flip loop on that output (`wsi.adoc:1670–1679,5827–5841,7011–7048,7173–7193,7397–7440,7573–7580`).

Prefer the explicit KMS host first for milestone 3: it can present software
pixels too. If direct display fails, give up exclusive ownership before
trying KMS with permission. Without permission, stay windowed or headless
(`docs/design/linux-display.md:1–20`).

## LVGL: one operation can fall back

LVGL updates screen and layer layouts, clips child traversal and redraws
objects. In partial mode it divides an invalid area by the rows that fit,
then flushes each piece, including the short last one
(`core/lv_refr.c:107–190,350–375,715–765`). Follow a single fill:

1. `lv_draw_dsc_submit` captures the clip and tries the main draw unit.
   If it declines, LVGL tests its fallback, maps the layer, draws and unmaps.
   A failed map or unsupported draw logs a warning and can increment a
   dropped counter (`draw/lv_draw.c:145–210`).
2. The STM32 DMA2D unit names software as fallback. It accepts a square
   solid fill in one of four destination formats, including RGB565. A
   radius or gradient disqualifies the fill; scaling, rotation and bitmap
   masks are among the image exclusions. In asynchronous mode the next
   transfer waits for the previous completion interrupt
   (`draw/dma2d/lv_draw_dma2d.c:79–100,292–365`).
3. Flush waits for draw units and, when double buffered, the prior flush.
   The driver callback receives the area and buffer; `lv_display_flush_ready`
   clears the flushing flag. Finishing a DMA fill and finishing transfer
   to the panel are different events (`core/lv_refr.c:1470–1505,1513–1551`,
   `display/lv_display.c:686–701`).

Borrow the capability check, not the object graph or allocator. LVGL
allocates units and layers (`draw/lv_draw.c:75–86,286–290`). For Inuit,
first preflight the whole scene. Accelerate individual fills only on a
target with a verified shared writable layout, ordering and cache handoff.
Test an opaque fill followed by a rounded translucent edge and a glyph
overlapping both. A missing fallback must fail visibly to the caller.

### Where the Crepus template goes

`softwarecorporation/crepuscularity` lists **a workspace crate**
(`Cargo.toml:10–19` at root). `render_template_to_lvgl_xml` parses the
template, then `render_nodes_to_lvgl_xml` builds a `String` with a
`component` or `screen` and a `view`. Inputs become `lv_textarea`, buttons
become `lv_button`, eligible text becomes `lv_label` and the default is
`lv_obj` ([generator](https://github.com/softwarecorporation/crepuscularity/blob/e3ac4b1c414a16681cb2ed25aeb84df29298b6f3/crates/crepuscularity-lvgl/src/lib.rs#L37-L114),
`src/lib.rs:611–622,989–994,1086–1096`). The documented target writes XML
(`docs/lvgl.md:5–12,24–41` at root). Its tests check markup, not pixels.
Use the same template as a comparison fixture. Do not route Inuit through
LVGL Pro: Inuit lowers to View IR and resolves its own tree before layout
and scene construction (`docs/design/architecture.md:244–255,275–315`).

## Text, touch and headless input

LVGL's input callback feeds distinct pointer and keypad handlers; its
letter path looks up a font glyph descriptor (`indev/lv_indev.c:187–195,260–273`,
`draw/lv_draw_label.c:146–175`). Neither XML output nor display acquisition
supplies an Inuit field editor. Extend the [text-input study](text-input.md)
with two proposed tests for a host without a desktop:

- Reconstruct [type B touch slots][mt] by tracking ID. Apply calibration,
  panel rotation and scale once per `SYN_REPORT`. On [SYN_DROPPED][events],
  discard through the next report, query current state and cancel ambiguous
  captures. Replay a two-finger sequence with a lost release over a scrolled
  field. Require no spurious tap. Inuit's view uses device pixels for
  pointers and points for wheel motion (`docs/design/architecture.md:88–96`).
- Keep focus, selection and provisional text outside the driver. Feed
  committed text from a host input method or explicit on-screen keyboard,
  not raw key numbers. Replay composition, cancel, commit and backspace;
  compare the tree, selection and caret with fixed font bytes. Space's
  caller keeps field state and invokes `inuit_edit`; full OpenType shaping
  remains a milestone, not an assumed service on the board
  (`docs/design/architecture.md:126–132,358–361`). On phones keep the native
  services of milestone 4 (`docs/design/architecture.md:346–350`).

## A Raspberry Pi 4 frame budget

Assume an **800 × 480** output, linear 3,200-byte pitch, two buffers, one
synchronous scene reader and a 4 MiB application pool. These are chosen
limits for a Pi 4 experiment, not its reported mode or available RAM.
Use a hypothetical scene with tightly packed pages. Sizes follow
`docs/design/abi.md:58–82,128–147` and `crates/inuit-soft/src/lib.rs:25–32`.

| Simultaneously live | Calculation | Bytes |
| --- | ---: | ---: |
| Current and next BGRX scanout | 2 × 3,200 × 480 | 3,072,000 |
| One scratch arena, including the scene below | 1 MiB | 1,048,576 |
| Stack reservation, assumed | 64 KiB | 65,536 |
| Total for software drawing directly into the free slot | sum | 4,186,112 |
| Remaining in 4 MiB | 4,194,304 − 4,186,112 | 8,192 |

**Inside** the arena, 512 records × 64 = 32,768 bytes. Allow 64 masks
of 32 × 32 × 1 = 65,536 bytes total, one 128 × 128 × 4 picture = 65,536
and 65 page descriptions × 32 = 2,080. That is **165,920 bytes**, leaving
882,656 for nodes, layout, alignment, vector growth and temporary work.
This models a caller-supplied scene, not a promise the guest decodes an
image. The ABI document reports 748,600 working bytes for a *different*
companion fixture with 253 records and 82 pages (`docs/design/abi.md:135–144`).
Record count alone cannot set the arena size.

One extra tightly packed readback adds 1,536,000 bytes: **5,722,112**
before device storage. Even a pitch of 3,328 adds 122,880 across two
slots, erasing the direct path's margin. Charge actual allocation sizes,
not just visible rows. The pool excludes code, input documents, font
bytes, OS, driver allocations, caches and GPU staging. Measure stack on
the target; the guest ABI describes AMD64, not an ARM stack guarantee
(`docs/design/abi.md:15–18,118–126`).

For a panel accepting independent rectangle writes, two 16-row BGRX
bands would cost 102,400 bytes instead of two full frames. That requires
an origin-aware painter and panel transfer completion before reuse. It
does **not** replace a full-mode KMS framebuffer. `paint_region` currently
indexes target rows in screen coordinates (`crates/inuit-soft/src/lib.rs:123–149,185–199`).

The freestanding contract remains `no_std`, caller-owned memory, no global
allocator and no unwinding. `Full { needed }` or ABI `NO_ROOM` gives a
lower bound. Retry with more caller storage or retain the last good image.
Do not recycle scratch while any exported scene reader is live; overlap
requires another reservation (`docs/design/architecture.md:135–161`,
`docs/design/abi.md:28–30,130–133,149–155`).

## What would prove the paths work?

These are acceptance tests, not results. Start headless with the same
View IR, context, font and scripted events. Save software PNG, tree and
actions. Compare offscreen Vulkan and ES readback against that reference,
log device identity and extensions, and repeat without a GPU. Force a
short arena and padded rows with guard bytes. Verify retry gives a fresh
frame's pixels (`AGENTS.md:12–16`; `docs/design/linux-display.md:146–165`).

Then alternate A and B. Change the left edge in B and only the right edge
in the next frame destined for A. Comparing against B alone would leave
A's left edge stale. Keep history per slot or repaint all: `repaint`
requires that the prior records describe the **target's current pixels**
(`crates/inuit-soft/src/lib.rs:103–131`). Delay the flip, reject a modifier,
unplug and restore the output. Record fence, commit, release and reuse
separately. No headless pixel comparison establishes physical scanout,
latency, cache coherence, extension availability or memory high-water marks.

[v3d]: https://docs.mesa3d.org/drivers/v3d.html
[lima]: https://docs.mesa3d.org/drivers/lima.html
[mmu]: https://docs.kernel.org/gpu/v3d.html
[uapi]: https://docs.kernel.org/gpu/drm-uapi.html
[kms]: https://docs.kernel.org/gpu/drm-kms.html
[exchange]: https://docs.kernel.org/userspace-api/dma-buf-alloc-exchange.html
[libdrm]: https://android.googlesource.com/platform/external/libdrm/+/refs/heads/main/xf86drmMode.c
[gbm]: https://android.googlesource.com/platform/external/mesa3d/+/refs/heads/main/src/gbm/main/gbm.c
[tex]: https://registry.khronos.org/OpenGL-Refpages/es2.0/xhtml/glTexImage2D.xml
[precision]: https://registry.khronos.org/OpenGL-Refpages/es2.0/xhtml/glGetShaderPrecisionFormat.xml
[fbo]: https://registry.khronos.org/OpenGL-Refpages/es2.0/xhtml/glCheckFramebufferStatus.xml
[readback]: https://registry.khronos.org/OpenGL-Refpages/es2.0/xhtml/glReadPixels.xml
[finish]: https://registry.khronos.org/OpenGL-Refpages/es2.0/xhtml/glFinish.xml
[mt]: https://docs.kernel.org/input/multi-touch-protocol.html
[events]: https://docs.kernel.org/input/event-codes.html

## Ranked lessons for Inuit

In order of implementation for the [existing milestones](../design/architecture.md#the-milestones):

1. **3 — Linux display.** Prove the two-buffer copy on a split SoC first.
   Test import and Vulkan direct display separately against it.
2. **1 and 5 — headless and Space.** Set an arena limit, check the smallest
   failing frame and verify retry before allowing overlapping readers.
3. **3 and 6 — drawing.** Test the ES quad path and DMA-style capability
   checks with a single mixed scene and a complete software fallback.
4. **4 and 6 — input.** Replay normalized contacts and composition beside
   each platform's native field tests.
5. **7 — steady frames.** Track damage against each released slot and
   measure memory and transfer time before choosing partial updates.

## Ranked choices to avoid

1. **3.** Never infer display authority from a render node or a failed window.
2. **3 and 7.** Never release the newly displayed buffer on its own flip,
   or equate a completed draw with a completed panel transfer.
3. **5.** Do not hide a readback frame, allocator or second scene in a
   supposedly fixed memory budget.
4. **1 and 6.** Do not substitute generated LVGL XML for View IR or accept
   a dropped operation as successful rendering.
5. **4 and 6.** Do not turn raw key codes into text or leave a lost touch
   captured by the next field.
