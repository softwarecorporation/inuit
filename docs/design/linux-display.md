# Presenting an Inuit frame on Linux

The Linux host owns the connection, event loop, buffers and display permissions.
It speaks the local Wayland or X11 protocol directly. Only an explicit request
from a session that controls the display selects KMS. A failed window connection
never authorizes a modeset. No toolkit, display socket or device file belongs in
the [shared renderer](architecture.md#one-interface-over-metal-vulkan-and-the-processor).

## Desktop GLES

On x86-64 GNU/Linux, build with the Inauguration compiler and Mesa runtime
packages below. No EGL or GLES headers are required.

```sh
INUIT_GLES=1 cargo run -p inuit --bin inuit --features inuit-gpu/gles -- window \
  examples/companion/CompanionScreen.inui --context examples/companion/context.json \
  --font examples/fonts/Geist-Regular.ttf
```

The `gles` feature links EGL and GLES only when Inauguration builds the binding.
With `INUIT_INAUGURATION=off` or no usable compiler, even `--all-features`
keeps Vulkan and software without those links. Set `INUIT_INAUGURATION=required`
to reject fallback. The build looks for `in` on `PATH`, then in `~/.cargo/bin`.
Only `INUIT_GLES=1` selects the compiled bindings
instead of probing Vulkan for a desktop window. One worker owns the process's
surfaceless EGL display and retains its context and storage between frames.
Use this mode only when no other library shares that display: `eglTerminate`
affects all its contexts. A second concurrent Inuit window uses software.
The [desktop renderer](../../crates/inuit-gpu/src/gles.rs) packs the same
scene as Vulkan, dispatches GLES 3.1 compute and reads back BGRX for the
ordinary Wayland or X11 buffers. The worker keeps the last successful input
if its allocation fits in 2 MiB. When every packed word matches, including
dimensions, drawing records and referenced page bytes, the worker reads the
existing result into a fresh picture without uploading or dispatching again.
Larger inputs and failed dispatches drop the saved input. The worker keeps
no CPU copy of the returned pixels.

For [perspective meshes](architecture.md#perspective-inside-one-box),
the [GLES binding](../../crates/inuit-gpu/src/gles.in) requires either
`GL_EXT_gpu_shader5` or `GL_OES_gpu_shader5`. The `precise` qualifier keeps
transformed triangle edges aligned with the software sampler. Without either
extension, [dispatch refuses a mesh](../../crates/inuit-gpu/tests/gles/parity.rs)
with status 17 before writing pixels. Ordinary 2D draws need neither extension.

A refused context, a packed frame above
32 MiB or a dispatch failure selects software for that frame and the rest
of the window session. Headless PNG output stays on the processor.

## Offline GLES check

On x86-64 Linux, run `VK_DRIVER_FILES=/nonexistent sh scripts/inuit-gles-test.sh`
with the [Linux compiler pinned in CI](../../.github/workflows/ci.yml), cached
Cargo dependencies and Mesa's surfaceless EGL and GLES 3.1 libraries. Linux
CI runs this after the workspace tests, which populate the Cargo cache. On
Ubuntu the runtime packages are `libegl1`, `libegl-mesa0`, `libgles2` and
`libgl1-mesa-dri`. The check needs no display or Vulkan device. It also runs
the production desktop entry against the shared screen fixtures, checks
automatic selection without the opt-in and forces a GLES 3.0 refusal.

The [test](../../crates/inuit-gpu/tests/gles/parity.rs) uses the Vulkan packer
and changes the shader's version, precision declarations and descriptor syntax
for GLES. [Inauguration](../../crates/inuit-gpu/src/gles.in) owns
the context, uploads, compute passes and readback. Six frames compare 1,846
pixels against software, including a changed mask and picture, a blur, and a
retry after an invalid upload. The buffer grows from 1,156 to 6,220 bytes
and stays that size for smaller frames until reset. Six more 19 × 5 frames
reuse one mask twice and change the last byte of a second mask. All 2,280
bytes must match software, including the retry that recreates the context
with a 732-byte buffer. The same session then
draws the [Metal and Vulkan fixtures](../../crates/inuit-gpu/tests/parity.rs),
including the companion at 2×, clipped pictures and layered effects. Those
comparisons use the shared RGB tolerance, unlike the twelve byte-exact frames.
Buffer sizes are allocation requests, not measured GPU memory.

Two processes check fallback separately. With at least eight bits per RGBA
channel, Mesa offers an EGL configuration for an offscreen surface. Limiting
Mesa to GLES 3.0 then causes the 3.1 context request to return `EGL_BAD_MATCH`.
With GLES 3.1 available, requesting 32 bits per channel instead makes
`eglChooseConfig` succeed with zero matches. An EGL error fails that test.
Both processes check that no compute pass ran, paint into fresh software
buffers and compare all 7,384 bytes with the first process's readback.

Run `sh scripts/inuit-gles-test.sh window` to check presentation separately.
This needs libX11, Xvfb, xauth and ImageMagick. [Inauguration](../../crates/inuit-gpu/tests/gles/window.in)
opens a 390×844 window on a private 24-bit display. A fragment shader reads
the compute buffer directly and flips the rows for display. The [test](../../crates/inuit-gpu/tests/gles/window.rs)
captures the X11 root after each swap and checks every RGB pixel against
software, with distinct marks in opposite corners. The second frame changes
the companion text while keeping the window, context and programs.

A second run grows a 331×613 window to 390×844 and shrinks it back. After
each resize, Inauguration waits for X11 and sets the GL viewport before the
first draw. The test captures the window itself on the first swap and after
the text edit at each size, keeping the same EGL surface throughout.

A third run unbinds and destroys the surface after the first swap. It checks
for `EGL_BAD_SURFACE` before creating a replacement, since Mesa may reuse
the handle. The next frame uses the same X11 window, context and programs.

A fourth run keeps the window and surface but destroys the context. Binding
the old context must fail with `EGL_BAD_CONTEXT` before Inauguration creates
an unshared replacement. It clears the old buffer capacity, rebuilds both
programs and draws the edit. A third frame undoes the edit using the new
context. All three captures match software, including the corner markers.

Set `INUIT_X11_CAPTURES` to an existing directory to save the raw RGB captures.
CI uses Mesa's software driver. Deliberate destruction does not test driver
or device loss. The Linux host still selects Vulkan or software.

## Desktop entry point

The [Linux host](../../crates/inuit-window/src/linux/host.rs) exports the same
call from `inuit_window` as macOS. The caller supplies the initial content size
in points, a title and the screen, for example `Box::new(screen)` for an
`inuit::ScreenFrames`. The call runs the event loop until close or error.

```rust
pub struct Options {
    pub size: (f32, f32),
    pub title: String,
}

pub fn show(options: Options, frames: Box<dyn Frames>) -> Result<(), String>;
```

The Linux implementation selects
Wayland when `WAYLAND_DISPLAY` is set, otherwise local `DISPLAY`. Each host
decodes wire events into ordered `Input` batches. As on macOS a click is
press then release, positions are device pixels and wheel motion is in points.
Positive wheel deltas move the viewport right or down. X11 buttons 4–7
send one 16-point step per press. Wayland keeps fractional deltas and sums
both axes into one vector per `wl_pointer.frame` (version 5). Older pointers
send each axis immediately. A pointer leaving discards any unfinished vector.
The [keyboard](../../crates/inuit-window/src/linux/keys.rs) keeps US evdev positions
and conventional modifier bits for shortcuts and key capture. For text,
[Wayland](../../crates/inuit-window/src/linux/wayland/desktop.rs) receives files
in order with `recvmsg` and reads the compositor's `wl_keyboard.keymap` with
`nativelite-xkb`, a Rust parser with no system library requirement. It looks up
evdev code + 8 with the current modifier mask and layout group. Without an XKB
map it falls back to US positions. [X11](../../crates/inuit-window/src/linux/x11/keyboard.rs)
negotiates XKB 1.0 so each core key event identifies its active layout group.
`XkbGetMap` supplies each key's groups, symbols and modifier masks. This
distinguishes the third and fourth groups from extra levels such as AltGr,
which the core columns alone cannot do. XKB map and keyboard notifications
refresh the lookup. The client bounds the reply by the declared type, key
and symbol counts before allocation, then checks that each group's key type
fits its symbol row. Without XKB the client uses the first plain and Shift
pair from `GetKeyboardMapping` and refreshes on core `MappingNotify`.
Both [compose](../../crates/inuit-window/src/linux/compose.rs) thirteen dead accents
and a small set of Compose pairs. The [window test](../../crates/inuit-window/tests/linux/main.rs)
checks both acute accent orders on each backend: `Compose ' a` gives `á`,
`Compose e '` gives `é`, and the next `x` stays plain.
Focus loss and layout changes clear pending
composition. Wayland tracks pointer and keyboard focus independently. Entering
another surface cancels the old focus; a late leave for that surface cannot
clear fresh focus here. On keyboard focus loss, the client sends a release for
each modifier it reported as held, even if the physical release goes to another
window. Left and right Shift share one state. Caps Lock stays a toggle. The
[Sway test](../../crates/inuit-window/tests/linux/main.rs) releases Shift on
another output and checks that the screen receives Shift up before the next
letter. The [Xvfb test](../../crates/inuit-window/tests/x11.rs)
switches from US international to plain US and then French in one window.
With Caps Lock on, the US Q key changes from `Q` to `A` as the map changes
to French. Shift reverses it to `a`.
In a US/French/German/Spanish map it checks `;`, `m`, `ö` and `ñ` on one
physical key. French AltGr and Shift+AltGr give `æ` and `Æ` on the US Q key.
Releasing Menu with a pending French accent restores US `q` and `2`.
X11 also releases held modifiers once on focus loss and ignores late drag
and button-up events from the interrupted press. A temporary keyboard grab
leaves the pointer press intact, unlike an actual change of focus.

X11 requests detectable autorepeat from XKB. When supported, only a physical
release ends a press. As on Wayland, holding a Compose prefix or the Backspace
that cancels it produces no extra input. Holding the last `e` in Compose `o e`
types `œ` once, then ordinary `e` characters. Servers without detectable repeat
still send synthetic release/press pairs indistinguishable from separate taps.

With `linux-key-origin`, `show_with_origin` reports Enter, keypad Enter and
Space through `linux_down` before translation. Check for pending composition
and pair `linux_release` by evdev code, not by keysym. Discard held presses
on `linux_cancel` (focus, seat or layout change). Process callbacks in order
before the input at their index, including the end of the batch. Release and
cancel can return `true` to request a frame without other input. The X11
repeat limitation above also applies to these callbacks.

Wayland binds the first `wl_seat` up to version 5. If it disappears, the
client cancels the press and repeat, releases held modifiers and binds the
next advertised seat, even if the first sent no leave event. A keymap still
in flight for a retired keyboard consumes its own file descriptor so the
replacement keyboard reads its own layout. The client keeps no retired
keyboard IDs, even on versions 1 and 2 without `wl_keyboard.release`. The
[socket test](../../crates/inuit-window/src/linux/wayland/desktop/tests.rs)
checks that the replacement inherits neither Shift nor an unfinished click.

Wayland uses `wl_keyboard.repeat_info`
for the delay in milliseconds and rate in keys per second. A zero rate or
missing repeat settings disable repeat. The [timer](../../crates/inuit-window/src/linux/wayland/desktop/repeat.rs)
tracks the most recent repeatable XKB key and looks up its symbol with the
current modifiers on each tick. Releasing that key, losing keyboard focus or
capability, or changing keymap or layout group cancels it. Returning focus
does not replay held keys. The client draws the initial press before repeating
and waits for a free frame before generating another tick. A release in the
socket snapshot below cancels a late tick. The Sway test checks release,
focus and zero rate.
System input methods, clipboard, reconnect and
GPU memory export remain separate work.

Wayland and X11 use the first [Vulkan](../../crates/inuit-gpu/src/vulkan.rs)
compute queue on a device that does not report `VK_PHYSICAL_DEVICE_TYPE_CPU`.
They skip CPU drivers such as Lavapipe even when one appears before a GPU.
The host reads back tight BGRX rows. If no eligible queue exists or initialization
or rendering fails, the host uses `inuit-soft` for that frame and the rest of
the session. [Desktop GLES](#desktop-gles) is opt-in. Explicit `Renderer::new()` calls still
accept CPU devices. To check both paths, set `VK_DRIVER_FILES` to the Lavapipe
ICD JSON alone and run `cargo test -p inuit-gpu --features vulkan --lib
cpu_vulkan_is_explicit_only -- --ignored`.

By default the host checks for program updates every 16 ms when idle.
On X11, a settled Rune window waits for the next event instead. Pending
input and animations keep the timed checks. A client with an independent
timer or a background update must keep the default: neither wakes an X11 read.

The [KMS module](../../crates/inuit-gpu/src/kms.rs)
covers flip state and event decoding only. KMS and DMA-BUF below are proposals.

## Step 1: host pixels

The [window host](../../crates/inuit-window/src/linux/host.rs) keeps one
software pixel target per window. It can reuse the previous drawing records
when pixel dimensions, scale and every mask page's dimensions and nonzero
identity match. A missing or zero identity forces a full repaint. The host
limits history to 16,384 records and 256 mask identities. Over either limit
the current and next frames repaint in full. Pictures always damage their
bounds because their bytes can change in place. An empty scene clears old
ink. Invalid effect records leave a blank target and invalidate history.

Software damage limits which pixels the painter replays, including any blur
expansion. Both presenters can copy a larger region from the completed target.

### Wayland window

The [Wayland host](../../crates/inuit-window/src/linux/wayland/desktop.rs) has two
slots, allocated on demand. It reuses a free buffer of the current size before
allocating an empty slot. If both are busy it keeps dispatching events.
On resize it destroys obsolete free buffers immediately. A busy buffer survives
until release, even if the next frame callback arrives first. Once released,
an obsolete buffer needs no further draw or callback to free its shared memory.

Surface damage describes the change since the last commit. Each shared file
instead needs every change since its own last update. A new slot starts with
the full frame pending. Each draw expands the pending rectangle of both
matching slots, but writes only to the selected free file. For a rectangle
wider than half the buffer, one write covers the affected rows. Otherwise
each write covers just the changed span of a row. `write_all_at` retries
interruptions and short writes. An error stops the window before attachment.
GPU frames, changed pixel size or scale, and multiple draws in one frame
use the full buffer. An unchanged frame can still repair a stale slot. It
attaches and commits as usual, without a `damage_buffer` request. The
[socket test](../../crates/inuit-window/src/linux/wayland/desktop/tests.rs)
checks both files against full paints as slots return out of order.

On headless Sway 1.10.1 with Pixman, five alternating release pairs compared
full writes with slot repair using the [320-row inputs](../benchmarks/renderers.md#repeat-the-320-row-trace),
`ScreenFrames`, Geist at 2× and Inauguration 0.9.322. These are medians of
per-run median client CPU times, from frame work to the next callback entry,
and successful shared-file bytes per frame. They exclude compositor CPU and
do not measure display latency. Peak client RSS was 69.94 versus 69.88 MiB.

| Frames | CPU ms, full → repair | Bytes, full → repair |
| --- | ---: | ---: |
| First 2× draw including screen construction | 21.14 → 25.10 | 5,266,560 both |
| Unchanged, 21–140 | 1.845 → 0.118 | 5,266,560 → 0 |
| Alternating label edit, 161–280 | 3.296 → 1.838 | 5,266,560 → 468,000 |
| Scroll ±12 points, 302–421 | 12.63 → 12.43 | 5,266,560 both |
| Alternate 800 × 1600 and 780 × 1688, 422–453 | 16.92 → 16.11 | 5,120,000 or 5,266,560 both |

Scroll began with 400 points at frame 281, then alternated +12 and −12.
Cold, scroll, resize and peak memory ranges overlapped. Only unchanged frames
and edits consistently saved CPU. A separate run compared 11 Sway captures
with fresh paints, including the edited label, scroll and return from resize.

The compositor may withhold frame callbacks while the window is hidden.
A configure or scale change can therefore use a free slot immediately,
keeping the outstanding callback to pace the next ordinary redraw.

Before a client-requested frame (`Frames::needs_frame`) or a due repeat,
the host takes one `FIONREAD` count of the bytes waiting on the socket.
It handles complete messages in that prefix before advancing the animation:
a frame callback can precede a tap on the previous picture. Input alone
does not start a batch. Neither does a configure or scale change.

New motion cannot extend the byte budget. Nonblocking receives keep a
partial header or body for the next read without delaying a ready draw.
Work scales with the queued bytes, with no fixed time or event limit.
An incomplete message or input arriving after the snapshot can reach a
later frame. The host does not reconstruct the picture on screen at the
input timestamp.

Pointer positions stay in surface coordinates until a buffer is free. The
host converts the whole input batch with the scale of the frame it draws,
so a scale change cannot split a stationary click. Wheel deltas stay in points.
Leaving the surface or losing the pointer cancels the press. After re-entry
only a fresh press can start a drag or activate a control on release.

1. On the compositor socket, use `wl_display.get_registry` and `wl_registry.bind`
   for `wl_compositor` (version 4 or later), `wl_shm` and `xdg_wm_base`.
   Answer `ping` with `pong`. Call `create_surface`, `get_xdg_surface` and
   `get_toplevel`. Commit once **without a buffer**. Apply `xdg_toplevel.configure`
   dimensions (choose any unspecified size) and acknowledge the corresponding
   `xdg_surface.configure` with `ack_configure(serial)` before attaching pixels.
   [xdg-shell protocol](https://wayland.app/protocols/xdg-shell)
2. Size one `memfd_create` file per slot and pass it with `SCM_RIGHTS` in
   `wl_shm.create_pool`. Create an `XRGB8888` buffer at offset zero with
   pitch four times its pixel width. Repair the shared file without a client
   mapping. Issue `wl_surface.attach(buffer,0,0)`, `damage_buffer` in pixels
   for nonempty changes, `frame` if none is pending and `commit`. Dispatch `wl_callback.done`
   to pace redraws. Only `wl_buffer.release` frees a shared-memory slot.
   [Shared files](https://man7.org/linux/man-pages/man2/memfd_create.2.html) ·
   [Wayland core](https://wayland.app/protocols/wayland)
3. For fractional scale, use `wp_fractional_scale_v1.preferred_scale / 120`,
   render at the scaled size, keep buffer scale at one and set
   `wp_viewport.set_destination` to the logical size. Without both extensions
   the host uses one pixel per point.
   [Scale and viewport rules](../research/linux-drm-compositors.md#fractional-scaling)

Set `INUIT_TRACE_PRESENTATION=1` to trace Wayland pixel commits to stderr.
Match lines by `frame`, not by reusable `buffer` ID. `submitted` records the
local commit write and `released` records receipt of `wl_buffer.release`,
both in `CLOCK_MONOTONIC` nanoseconds. Neither proves display.
`wp_presentation` v1 reports `discarded` or `presented` with seconds and
nanoseconds in the compositor's `clock_id` domain. Compare with the local
clock only when the domains agree. Check `flags` before treating the time as
hardware measured (bit 1) or hardware confirmed (bit 2). Zero `refresh_ns`
or `sequence` means unavailable. The host never waits for feedback: it logs
`unknown` when the extension is absent, eight feedback IDs are still in use,
or a result is invalid or lost, including at shutdown.
[Presentation time](../research/presentation.md#wayland)

### X11 window

The [X11 host](../../crates/inuit-window/src/linux/x11.rs) uses a local Unix
socket, never TCP. It offers the matching `MIT-MAGIC-COOKIE-1` from `XAUTHORITY`
or `~/.Xauthority` when present. The server decides access. Read the setup reply's
visual masks, image byte order, bits per pixel, scanline padding and maximum
request length. Use BGRX unchanged only for matching little-endian, depth-24,
32-bit TrueColor with RGB masks `0xff0000`, `0xff00`, `0xff`. Reject
other layouts. Send `CreateWindow` with `Exposure` and `StructureNotify`,
`CreateGC`, then `MapWindow`. Redraw on `Expose` and resize on `ConfigureNotify`.
Send `PutImage(ZPixmap)` in tiles that fit the request limit. For a single
software draw, start with the replay bounds. If damage spans more than half
the width and at least two damaged rows fit in one request, send whole rows
instead of packing the narrower spans. Keep a single row at its exact width.

Upload the full image on first use, invalid history or GPU output. Exposure
and resize also require a full upload, even if the painter had no work.
Multiple draws in one frame require the full image because the server never
received the intermediate draws. Otherwise, empty damage sends no `PutImage`
and emits no submission trace. If a write or flush fails, the host returns
the error without reporting that frame as submitted, even if it sent earlier
tiles.
[X11 setup, requests and events](https://www.x.org/releases/current/doc/xproto/x11protocol.html)

With `INUIT_TRACE_PRESENTATION=1`, stderr reports `submitted` after the last
tile flushes to the local socket. At that same `CLOCK_MONOTONIC` sample
(`monotonic_ns`), `released storage=client_copy` means the caller can reuse
the source pixels. There is no shared buffer or server release event.
`PutImage` has no reply. Even a later server round trip would establish
processing order only. No pixmap is submitted through
[X11 Present](../research/presentation.md#x11-present), so every submitted
frame reports `unknown reason=put_image` for display.

For future shared GPU storage, require [DRI3](https://gitlab.freedesktop.org/xorg/proto/xorgproto/-/blob/master/dri3proto.txt)
and [Present](https://gitlab.freedesktop.org/xorg/proto/xorgproto/-/blob/master/presentproto.txt)
1.4 with `PresentCapabilitySyncobj`. Query supported modifiers, then use
`DRI3PixmapFromBuffers`, `DRI3ImportSyncobj`, `PresentSelectInput` and
`PresentPixmapSynced` with acquire and release points. Use `PresentCompleteNotify`
for timing, the release point for reuse. Otherwise keep `PutImage`.

## Step 2: a Vulkan swapchain on the window (proposed)

Follow the [Android presenter](../../crates/inuit-gpu/src/android.rs) in a new
Linux presentation module. Keep scene packing and painting unchanged. The only
choice in `vulkan.rs` should be the output target: host readback or transfer
to the acquired image. Keep step 1 for unsupported surfaces and devices.

1. Enable `VK_KHR_surface` and `VK_KHR_wayland_surface` or `VK_KHR_xlib_surface`.
   `vkCreateWaylandSurfaceKHR` needs live `wl_display` and `wl_surface` proxies.
   `vkCreateXlibSurfaceKHR` needs a live Xlib `Display` and the window XID.
   The direct clients have socket descriptors and object numbers, **not**
   those native library objects. Neither casting the numbers nor opening a
   second Wayland connection for the existing surface works.
2. Select a compute queue that can present, enable `VK_KHR_swapchain`, and
   negotiate extent, FIFO mode and a compatible BGRX/BGRA transfer destination.
   Acquire an image, wait on acquisition before transfer, barrier shader writes
   for transfer reads, copy buffer to image, transition to `PRESENT_SRC_KHR`
   and signal the image's presentation semaphore for `vkQueuePresentKHR`.
3. As in `present` and `settle`, keep storage until its submission fence signals.
   Reuse the presentation semaphore only after reacquiring that image and
   waiting for acquisition. Keep processing input when busy. Rebuild on resize,
   suboptimal or out-of-date results and retire the old chain after presentation
   completes. Never treat submission as a measurement of visibility.

Choose the route when building this step. Record why, including driver support,
release synchronization, fallback behaviour and measured transfer cost:

- Where necessary, load `libwayland-client` or `libX11` at run time only for
  Vulkan surface integration. Keep the required native objects alive through
  surface destruction. On Wayland the native connection must own the surface
  from creation and dispatch its events. Never let two readers share the socket.
  Record each library and its licence in `THIRD_PARTY.md` before using it.
- On Wayland, bypass the Vulkan window surface entirely: export each Vulkan
  image as a [DMA-BUF](#dma-buf-and-synchronization), import it as a `wl_buffer`
  and attach it on Inuit's own connection. This keeps the direct protocol but
  requires compatible modifiers and an explicit plan for release fences.

Compare both paths on the same device, scene and size, including completion
rather than timing only queue submission. Step 1 reads 390 × 844 × 4 = 1,316,640
bytes per companion frame before the display copy. The public `Renderer::render`
includes packing, drawing, waiting and reading. Timing it cannot isolate the
copy in `Storage::read`. Step 2 should eliminate the host pixel transfer.

## Step 3: atomic KMS without a compositor (proposed)

The caller needs an active seat, an authorized `/dev/dri/cardN` file with DRM
master and a connected output. A render node cannot modeset. Obtain the file
from the session or acquire master with `DRM_IOCTL_SET_MASTER` where permitted.
Stop submitting on session pause. Reprobe after resume or hotplug.
[Device access](../research/linux-drm-compositors.md#the-device-files-a-program-can-open)

The names below omit `DRM_IOCTL_MODE_` for mode ioctls and `DRM_MODE_` for
flags. See the [ioctl list](https://github.com/torvalds/linux/blob/master/include/uapi/drm/drm.h),
[request structures](https://github.com/torvalds/linux/blob/master/include/uapi/drm/drm_mode.h)
and [KMS properties](https://docs.kernel.org/gpu/drm-kms.html).

1. Set `DRM_CLIENT_CAP_ATOMIC` with `DRM_IOCTL_SET_CLIENT_CAP`. Reject legacy
   devices. Use `GETRESOURCES`, `GETCONNECTOR`, `GETENCODER`, `GETPLANERESOURCES`
   and `GETPLANE` to select one mode and a primary plane compatible with the
   same CRTC. `possible_crtcs` bits index the resource array, not object IDs.
   Resolve property IDs with `OBJ_GETPROPERTIES` and `GETPROPERTY`. Read blobs
   with `GETPROPBLOB`. Save the state to restore before changing it.
2. For host pixels require `DRM_CAP_DUMB_BUFFER`. Use `CREATE_DUMB` (32 bpp),
   `MAP_DUMB` and shared `mmap` on the card file with the returned offset and
   size. Register each handle and pitch with `ADDFB2` as `DRM_FORMAT_XRGB8888`.
   This scans out the copy, not Vulkan's storage.
3. Use `CREATEPROPBLOB` for the mode. Set connector `CRTC_ID`, CRTC `MODE_ID`
   and `ACTIVE=1`, plane `CRTC_ID` and `FB_ID`. Set `SRC_X/Y/W/H` in 16.16
   and `CRTC_X/Y/W/H` in pixels to cover the full mode. Test `ATOMIC` with
   `ATOMIC_TEST_ONLY | ATOMIC_ALLOW_MODESET`, then do a blocking `ATOMIC`
   with `ATOMIC_ALLOW_MODESET`. The first framebuffer is now current.
4. Test each replacement with `ATOMIC_TEST_ONLY`. Submit with `ATOMIC_NONBLOCK |
   PAGE_FLIP_EVENT` and unique `user_data`. Serialize submission and event
   handling. Keep at most one accepted flip pending. Neither a test nor a failed
   commit changes the current buffer. On `EBUSY`, dispatch events before retrying.
5. `poll` and `read` the card file. Decode each length-delimited record. Only a
   matching `DRM_EVENT_FLIP_COMPLETE` promotes the pending buffer and frees the
   **previous** one. `Scanout::event` requires `DRM_CAP_CRTC_IN_VBLANK_EVENT`
   and matches both the cookie and the CRTC. Never
   infer release from a timeout. Drain and restore or disable the output before
   `RMFB`, `munmap`, `DESTROY_DUMB`, `DESTROYPROPBLOB` and returning the seat.
   [Flip sequence and event semantics](../research/linux-drm-compositors.md#putting-a-buffer-on-the-screen-with-kms)

## DMA-BUF and synchronization

For a future export path, intersect the renderer's format and modifier pairs
with the consumer's: Wayland surface feedback, `DRI3GetSupportedModifiers` or
the KMS plane's `IN_FORMATS`. Zero means linear. Reject `DRM_FORMAT_MOD_INVALID`
for explicit import. Carry width, height, FourCC, actual modifier and each
plane's fd, offset and stride. Keep the allocation alive through release.
If negotiation or import fails, use the host copy.
[Kernel buffer exchange](https://docs.kernel.org/userspace-api/dma-buf-alloc-exchange.html)

- **Vulkan producer:** check exportability with `vkGetPhysicalDeviceImageFormatProperties2`.
  Use `vkCreateImage` with DRM modifier tiling, `vkAllocateMemory` with DMA-BUF
  export enabled and `vkBindImageMemory`. Query `vkGetImageDrmFormatModifierPropertiesEXT`
  and `vkGetImageSubresourceLayout` per memory plane. Export with `vkGetMemoryFdKHR`.
  Transfer queue ownership to the external consumer and reacquire after release.
  [Modifiers](https://docs.vulkan.org/refpages/latest/refpages/source/VK_EXT_image_drm_format_modifier.html) ·
  [DMA-BUF](https://docs.vulkan.org/refpages/latest/refpages/source/VK_EXT_external_memory_dma_buf.html) ·
  [Ownership barriers](https://docs.vulkan.org/spec/latest/chapters/synchronization.html)
- **GPU completion:** export a submitted binary semaphore as a `SYNC_FD` with
  [`vkGetSemaphoreFdKHR`](https://docs.vulkan.org/refpages/latest/refpages/source/vkGetSemaphoreFdKHR.html).
  For window timelines use `DRM_IOCTL_SYNCOBJ_FD_TO_HANDLE` with the sync-file
  import flag, then `DRM_IOCTL_SYNCOBJ_TRANSFER` to the acquire point. Use a
  release timeline per slot. Watch the release point with `DRM_IOCTL_SYNCOBJ_EVENTFD`
  and `poll` for signal, not just fence availability.
  [DRM sync objects](https://docs.kernel.org/gpu/drm-mm.html#drm-sync-objects)
- **Wayland import:** use `zwp_linux_dmabuf_v1.get_surface_feedback`,
  `create_params`, `add` per plane and `create`. Wait for `created`. With
  `wp_linux_drm_syncobj_manager_v1`, use `import_timeline` and `get_surface`.
  Set `set_acquire_point` and `set_release_point` before each buffered commit.
  Wait for release, not `wl_buffer.release`. Without explicit sync use the
  shared-memory path on a surface without the sync object.
  [DMA-BUF](https://wayland.app/protocols/linux-dmabuf-v1) ·
  [Explicit sync](https://wayland.app/protocols/linux-drm-syncobj-v1)
- **KMS import:** require `DRM_CAP_ADDFB2_MODIFIERS`. Convert fds with
  `DRM_IOCTL_PRIME_FD_TO_HANDLE`, then use `ADDFB2` with `FB_MODIFIERS`.
  Pass the sync file as plane `IN_FENCE_FD` or poll it before submission.
  Close the caller's fence fd after use. Close each distinct imported handle
  once with `DRM_IOCTL_GEM_CLOSE` after retirement.
  [DRM UAPI](https://docs.kernel.org/gpu/drm-uapi.html) · [Fence handling](../research/linux-drm-compositors.md#waiting-for-the-graphics-processor-without-blocking)
- **CPU writes to mapped DMA-BUF:** require a known CPU-writable linear layout.
  Wait for release and outstanding users (`POLLOUT` for implicit fences).
  Bracket writes with `DMA_BUF_IOCTL_SYNC` using `START | WRITE` then `END | WRITE`.
  This maintains cache coherency, not exclusive access.
  [CPU access](https://docs.kernel.org/driver-api/dma-buf.html#cpu-access-to-dma-buffer-objects)

## Run checks

- `cargo check -p inuit-gpu --features vulkan --target x86_64-unknown-linux-gnu`
  needs the Rust target, no display. The caller passes `Scanout::submit` a
  closure that issues `DRM_IOCTL_MODE_ATOMIC` for the selected framebuffer
  with the supplied flags and cookie. The [tests](../../crates/inuit-gpu/src/kms.rs)
  substitute a recording closure and synthetic events.
- With a Vulkan loader, driver and readable font, run `cargo test -p inuit-gpu --features vulkan --test parity vulkan_parity -- --nocapture`.
  Set `INUIT_TEST_FONT` to a font path if needed. Expect zero pixels beyond
  tolerance. [Parity](../../crates/inuit-gpu/tests/parity.rs#L33-L65) checks
  pixels, not presentation. Run `cargo test -p inuit-gpu --lib kms` for flip
  logic without display hardware. Check that tests actually ran.
- `cargo test -p inuit-window --lib linux::` runs the wire and input fixtures
  without a display. On Linux a [socket peer](../../crates/inuit-window/src/linux/wayland/desktop/tests.rs)
  withholds a callback and releases each buffer separately during resize.
  Manual checks still include fractional scaling on
  a physical output, and obscuring and revealing a window.
- The [Linux CI step](../../.github/workflows/ci.yml) runs the [companion test](../../crates/inuit-window/tests/linux/main.rs)
  on private 390 × 844 displays. Xvfb and headless Sway each show a software
  frame. A second Xvfb run requires Vulkan. Each compares every displayed RGB
  byte with its offscreen reference before and after a live resize to 360 × 800
  points (450 × 1000 pixels at 125% on Sway, 360 × 800 pixels on X11).
  X11 also compares the entire client after resize bursts ending at 359 × 773
  and 387 × 839, including the last partial image band.
  Sway also checks a wheel event at 150% (558 × 1212 pixels) before the
  final resize. The test clicks the second action (`choose:1`) at the new scale,
  then sends Down and `a`. Sway gets its keyboard from a nested X11 output;
  the window and screen capture use only its headless Wayland output.
  German AltGr selects a level without sending shortcut Alt or cancelling a
  pending accent. The test checks this with dead acute and AltGr+A (`ǽ`),
  Caps Lock with Shift, a nonprinting Neo key and physical Alt+Y. It switches
  to French for physical Ctrl+A, then to US international for dead keys and Compose.
  The nested X11 keyboard resets the group on every key, so a [virtual keyboard](../../crates/inuit-window/tests/linux/groups.py)
  sends Sway one US/French/German/Spanish map. The same key gives `;`, `m`, `ö`
  and `ñ` and their shifted forms. The test checks French AltGr `æ` and `Æ`,
  Caps Lock across groups and cancellation of a dead accent on return to US.
  The Vulkan run also checks the software reference within `inuit_gpu::TOLERANCE`
  and logs the median of nine render-through-readback calls after one warm-up.
  Mesa on CI need not use a physical GPU. Do not use that time as a hardware result.
- On an isolated [VKMS](https://docs.kernel.org/gpu/vkms.html) seat, reject an
  invalid test commit without changing the current image. Flip A to B and
  verify only A becomes writable on completion. Repeat on a physical output
  with a supported modifier and delayed acquire fence. Check mode restoration
  on exit. These are acceptance checks, not recorded hardware results.
