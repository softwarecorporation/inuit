# Presenting an Inuit frame on Windows

`inuit_window::show(Options { size, title }, Box::new(screen))` runs until
close or error. `inuit window` uses the same entry point. Supply `--font`
with a TrueType or OpenType file, as in the [companion command](../../README.md).

The [Win32 host](../../crates/inuit-window/src/windows/mod.rs) enables per-monitor
DPI awareness on the calling thread and restores it on exit. It divides client
pixels by DPI / 96 for layout and sends pointer positions in client pixels.
Exposure, resize, a DPI change, input or `Frames::needs_frame()` schedules a
frame. The same screen owns editing through a resize. Windows translates
printable keys to UTF-16. The [IMM handler](../../crates/inuit-window/src/windows/ime.rs)
sends preedit text and a UTF-16 caret to the field, commits a result once and
cancels any remaining mark on focus loss. Windows owns the candidate list.
The Wine probe exercised a mixed Japanese and supplementary-character result,
cancellation and ordinary typing. Installed Windows IMEs still need a native
run. Clipboard and UI Automation remain open.

## Vulkan presents without readback

The [presenter](../../crates/inuit-gpu/src/vulkan/windows.rs) creates a Win32
surface and selects a compute queue that can present to it. It copies the
shader's output buffer into an acquired BGRA swapchain image and transitions
it to `PRESENT_SRC_KHR`. FIFO presentation waits on a semaphore for that image.
The submission fence protects the storage and acquisition semaphore, not the
presentation. A resize drains the queue before releasing the old chain. The
next submission must reset the fence even when the resize released the storage.

If direct presentation fails, the host tries offscreen Vulkan and then
`inuit-soft` on the same borrowed records without replaying input. Both give
top-down BGRX rows to `SetDIBitsToDevice`. GDI draws no controls or text.

## Two tests distinguish the paths

The [Windows CI step](../../.github/workflows/ci.yml) disables Vulkan drivers
for the companion test only. `BitBlt` reads the actual client DC into a DIB.
Every BGR channel must match a separate software painting. The test posts a
press and release on “Ridge map” and Tab, and checks event order and `choose:1`.

With a desktop and Vulkan driver, run `cargo test -j 2 -p inuit-window --test windows swapchain_survives_resize_with_a_pending_frame -- --ignored --nocapture`
with `VK_INSTANCE_LAYERS=VK_LAYER_KHRONOS_validation` and the validation layer
installed. Check the output for validation errors even if the test passes.
This test submits directly, with no software fallback. It checks resize and
reuse, not the compositor's pixels or physical display timing.
