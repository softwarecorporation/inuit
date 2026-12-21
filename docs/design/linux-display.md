# Presenting an Inuit frame on Linux

The Linux host owns the connection, event loop, buffers and display permissions.
It speaks the local Wayland or X11 protocol directly. Only an explicit request
from a session that controls the display selects KMS. A failed window connection
never authorizes a modeset. No toolkit, display socket or device file belongs in
the [shared renderer](architecture.md#one-interface-over-metal-vulkan-and-the-processor).

**Implementation boundary.** [Vulkan](../../crates/inuit-gpu/src/vulkan.rs#L215-L216)
returns tightly packed BGRX in host memory after a [queue wait and copy](../../crates/inuit-gpu/src/vulkan.rs#L328-L349).
The single-CRTC [KMS module](../../crates/inuit-gpu/src/kms.rs) covers flip state
and event decoding only. The calls below describe proposed host code, not a
working window, a kernel connection or a Vulkan memory exporter.

Start with two presentation buffers. Copy each row from Vulkan or the
[software renderer](../../crates/inuit-soft/src/lib.rs) into a free
buffer using its actual pitch. Check dimensions, row lengths and offsets against
the allocation before copying. If both buffers are busy, keep the newest scene
and dispatch events. On resize, retain old storage until its consumer releases it.

## Wayland window

1. On the compositor socket, use `wl_display.get_registry` and `wl_registry.bind`
   for `wl_compositor` (version 4 or later), `wl_shm` and `xdg_wm_base`.
   Answer `ping` with `pong`. Call `create_surface`, `get_xdg_surface` and
   `get_toplevel`. Commit once **without a buffer**. Apply `xdg_toplevel.configure`
   dimensions (choose any unspecified size) and acknowledge the corresponding
   `xdg_surface.configure` with `ack_configure(serial)` before attaching pixels.
   [xdg-shell protocol](https://wayland.app/protocols/xdg-shell)
2. Size a `memfd_create` file with `ftruncate`, then `mmap` it shared.
   Use `wl_shm.create_pool` and `wl_shm_pool.create_buffer` at distinct offsets
   with `XRGB8888`. For each frame issue `wl_surface.attach(buffer,0,0)`,
   `damage_buffer` in pixels, `frame` and `commit`. Dispatch `wl_callback.done`
   to pace redraws. Only `wl_buffer.release` frees a shared-memory slot.
   [Shared files](https://man7.org/linux/man-pages/man2/memfd_create.2.html) ·
   [Wayland core](https://wayland.app/protocols/wayland)
3. For fractional scale, use `wp_fractional_scale_v1.preferred_scale / 120`,
   render at the scaled size, keep buffer scale at one and set
   `wp_viewport.set_destination` to the logical size.
   [Scale and viewport rules](../research/linux-drm-compositors.md#fractional-scaling)

## X11 window

Use an authenticated local Unix socket, never TCP. Read the setup reply's
visual masks, image byte order, bits per pixel, scanline padding and maximum
request length. Use BGRX unchanged only for matching little-endian, depth-24,
32-bit TrueColor with RGB masks `0xff0000`, `0xff00`, `0xff`. Convert or reject
other layouts. Send `CreateWindow` with `Exposure` and `StructureNotify`,
`CreateGC`, then `MapWindow`. Redraw on `Expose` and resize on `ConfigureNotify`.
Send `PutImage(ZPixmap)` in tiles that fit the request limit. Once the transport
has copied the bytes, the source is reusable. This says nothing about vblank.
[X11 setup, requests and events](https://www.x.org/releases/current/doc/xproto/x11protocol.html)

For shared GPU storage, require [DRI3](https://gitlab.freedesktop.org/xorg/proto/xorgproto/-/blob/master/dri3proto.txt)
and [Present](https://gitlab.freedesktop.org/xorg/proto/xorgproto/-/blob/master/presentproto.txt)
1.4 with `PresentCapabilitySyncobj`. Query supported modifiers, then use
`DRI3PixmapFromBuffers`, `DRI3ImportSyncobj`, `PresentSelectInput` and
`PresentPixmapSynced` with acquire and release points. Use `PresentCompleteNotify`
for timing, the release point for reuse. Otherwise keep `PutImage`.

## Atomic KMS without a compositor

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
- Once host code exists, alternate two distinct frames under local Wayland
  and X11. Resize, obscure and reveal the window. Log each slot's submission
  and release. Delay a release and verify no write reaches that slot.
- On an isolated [VKMS](https://docs.kernel.org/gpu/vkms.html) seat, reject an
  invalid test commit without changing the current image. Flip A to B and
  verify only A becomes writable on completion. Repeat on a physical output
  with a supported modifier and delayed acquire fence. Check mode restoration
  on exit. These are acceptance checks, not recorded hardware results.
