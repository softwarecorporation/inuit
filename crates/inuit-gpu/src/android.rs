//! Presents a screen on the surface of an Android window with Vulkan.
//!
//! Android has no layer for a graphics processor to draw into directly, as
//! Metal has on iOS. It gives a program a surface, and Vulkan makes a swapchain
//! on it. The same compute shader as the offscreen backend draws the records
//! into a storage buffer, and a copy puts the pixels into an image of the
//! swapchain, which is then handed to the surface. No graphics library sits
//! between Inuit and Vulkan.
//!
//! A pixel of the picture is blue, green, red and an unused byte. A surface
//! that takes it in that order has its swapchain made with the format
//! `B8G8R8A8_UNORM`, and the copy is recorded after the drawing, in one
//! submission. A surface that takes only red, green, blue and alpha in that
//! order has the two bytes exchanged on the processor between two submissions.
//!
//! The main thread of an Android program has a few seconds to answer the system,
//! and the time a graphics processor takes for a picture is not known. So no
//! call here waits for the queue for long. [`Presenter::present`] gives the
//! commands of a frame to the queue and returns, and [`Presenter::settle`]
//! hands the picture to the surface, or releases what the queue has finished,
//! on a later call.

use crate::vulkan::{pack, Instance, Renderer, Storage};
use crate::Source;
use ash::vk;
use core::ffi::c_void;

/// A surface of Android, as `<android/native_window.h>` declares it. It is the
/// handle that `ANativeWindow_fromSurface` gives for the surface of a view.
#[repr(C)]
pub struct ANativeWindow {
    data: [u8; 0],
}

// SAFETY: These are the functions of `libandroid`, and each takes a window that
// `ANativeWindow_acquire` keeps alive.
#[link(name = "android")]
unsafe extern "C" {
    /// Keeps the window alive until `ANativeWindow_release`.
    fn ANativeWindow_acquire(window: *mut ANativeWindow);
    /// Lets go of the reference that `ANativeWindow_acquire` made.
    fn ANativeWindow_release(window: *mut ANativeWindow);
    /// The width of the window in pixels.
    fn ANativeWindow_getWidth(window: *mut ANativeWindow) -> i32;
    /// The height of the window in pixels.
    fn ANativeWindow_getHeight(window: *mut ANativeWindow) -> i32;
}

/// The size of a window in pixels. Nothing is read from the window itself.
///
/// # Safety
///
/// `window` must be a window that is alive.
unsafe fn size(window: *mut ANativeWindow) -> (u32, u32) {
    // SAFETY: the caller promises that the window is alive.
    unsafe { (ANativeWindow_getWidth(window).max(0) as u32, ANativeWindow_getHeight(window).max(0) as u32) }
}

/// A reference to a window, released when it is dropped.
struct Window(*mut ANativeWindow);

impl Drop for Window {
    fn drop(&mut self) {
        // SAFETY: the reference was made by `ANativeWindow_acquire`.
        unsafe { ANativeWindow_release(self.0) };
    }
}

/// A swapchain with its images, made for one size of the surface.
struct Chain {
    handle: vk::SwapchainKHR,
    images: Vec<vk::Image>,
    /// The size of the images, in pixels.
    extent: vk::Extent2D,
    /// Signalled when an image the surface gave can be written, and waited for
    /// by the copy into that image.
    available: vk::Semaphore,
    /// Signalled when the commands of a frame have copied the picture into an
    /// image, and waited for by the presentation of that image.
    copied: vk::Semaphore,
    /// True when the images take red, green, blue and alpha in that order, and
    /// the two bytes of a pixel are exchanged on the processor before the copy.
    swap: bool,
}

/// What the queue still does with the picture of a frame.
enum Waiting {
    /// The queue draws the picture into the storage. When it has finished, the
    /// processor puts the pixels in the order the surface takes, and the queue
    /// copies them into an image. The two numbers are the size of the picture
    /// and the words its input takes, after which its pixels start.
    Exchanging { width: u32, height: u32, words: usize },
    /// The queue copies the picture, or has copied it, into an image that is
    /// shown, or waits to be shown.
    Copied,
}

/// The storage of a frame, kept while the queue may still use it.
struct Held {
    storage: Storage,
    /// Signalled when the last commands of the frame have finished.
    fence: vk::Fence,
    /// `None` until the commands of the frame are given to the queue.
    waiting: Option<Waiting>,
}

impl Drop for Held {
    fn drop(&mut self) {
        // SAFETY: the fence belongs to the device of the storage, which is alive
        // until the storage is released below, and nothing else uses it.
        unsafe {
            let device = self.storage.device().clone();
            if self.waiting.is_some() {
                // A storage is released by the call that saw the fence signalled,
                // so this waits only for a frame that is given up. The wait is
                // bounded: a device that is still busy after a second keeps the
                // storage, rather than stopping the program for longer.
                if device.wait_for_fences(&[self.fence], true, 1_000_000_000) == Err(vk::Result::TIMEOUT) {
                    core::mem::forget(core::mem::replace(&mut self.storage, Storage::none(device.clone())));
                }
            }
            device.destroy_fence(self.fence, None);
        }
    }
}

/// What [`Presenter::present`] did with a frame.
#[derive(Debug, PartialEq, Eq)]
pub enum Outcome {
    /// The commands of the frame are with the queue, which draws the picture
    /// and copies it to an image of the surface. The image is handed to the
    /// surface by the same call or by a later [`Presenter::settle`].
    Submitted,
    /// Nothing was given to the queue: it still has a frame, or the surface gave
    /// no image now. The same frame is given again on a later call.
    Busy,
}

/// Draws a screen with Vulkan and presents it on the surface of an Android
/// window. No call waits for the drawing.
pub struct Presenter {
    renderer: Renderer,
    /// The instance, which outlives the surface made on it.
    _instance: std::sync::Arc<Instance>,
    /// The functions of `VK_KHR_surface`, loaded from the instance.
    surface: ash::khr::surface::Instance,
    /// The functions of `VK_KHR_swapchain`, loaded from the device.
    swapchain: ash::khr::swapchain::Device,
    handle: vk::SurfaceKHR,
    window: Window,
    chain: Option<Chain>,
    /// The last frame, kept while the queue may still use its storage.
    held: Option<Held>,
    /// Set when the surface said that the swapchain no longer matches it.
    stale: bool,
}

/// A presenter that was moved to the thread that ends it.
struct Retired(Presenter);

// SAFETY: The presenter is used on one thread only: the thread it was moved to.
unsafe impl Send for Retired {}

impl Retired {
    /// Makes the queue idle and releases the presenter.
    fn finish(self) {
        drop(self.0);
    }
}

impl Presenter {
    /// Ends the presentation on a thread of its own, so that the thread of the
    /// program does not wait for the queue. The queue is made idle there before
    /// anything is released, so nothing is destroyed while the queue uses it.
    pub fn retire(self) {
        // When no thread can be made, the closure is dropped here and the
        // presenter with it, on the thread of the program.
        let retired = Retired(self);
        let _ = std::thread::Builder::new().name("inuit-surface".into()).spawn(move || retired.finish());
    }
}

impl Drop for Presenter {
    fn drop(&mut self) {
        // SAFETY: The queue is made idle first, so nothing of Inuit uses the
        // swapchain, its semaphores or the surface afterwards, and each is
        // destroyed once, before the instance the surface was made on.
        unsafe {
            let _ = self.renderer.device().device_wait_idle();
            self.held = None;
            if let Some(chain) = self.chain.take() {
                self.swapchain.destroy_swapchain(chain.handle, None);
                let device = self.renderer.device();
                device.destroy_semaphore(chain.available, None);
                device.destroy_semaphore(chain.copied, None);
            }
            self.surface.destroy_surface(self.handle, None);
        }
    }
}

impl Presenter {
    /// Presents on the surface of `window`. The window is kept alive until the
    /// presenter is dropped. A device is chosen that can compute and present to
    /// the surface.
    pub fn new(window: *mut ANativeWindow) -> Result<Self, String> {
        if window.is_null() {
            return Err("no window was given to present to".into());
        }
        // SAFETY: the reference is released by `Window` when the presenter is not made.
        let held = unsafe {
            ANativeWindow_acquire(window);
            Window(window)
        };
        // SAFETY: the instance enables the surface extensions before their
        // functions are loaded and used, the device is given the extension of
        // the swapchain only when the device has it, and a surface that is made
        // is destroyed before the instance it was made on.
        unsafe {
            let instance = std::sync::Arc::new(Instance::with(&[ash::khr::surface::NAME, ash::khr::android_surface::NAME])?);
            let surface = ash::khr::surface::Instance::new(&instance.entry, &instance.raw);
            let android = ash::khr::android_surface::Instance::new(&instance.entry, &instance.raw);
            let info = vk::AndroidSurfaceCreateInfoKHR::default().window(window.cast::<c_void>());
            let handle = android.create_android_surface(&info, None).map_err(|e| format!("Vulkan could not make a surface for the window: {e:?}"))?;
            let renderer = Renderer::on(
                std::sync::Arc::clone(&instance),
                &|device, family| surface.get_physical_device_surface_support(device, family, handle).map_err(|e| e.to_string()),
                &[ash::khr::swapchain::NAME],
            );
            let renderer = match renderer {
                Ok(renderer) => renderer,
                Err(e) => {
                    surface.destroy_surface(handle, None);
                    return Err(e);
                }
            };
            let swapchain = ash::khr::swapchain::Device::new(renderer.instance(), renderer.device());
            Ok(Self { renderer, swapchain, _instance: instance, surface, handle, window: held, chain: None, held: None, stale: false })
        }
    }

    /// The size of the surface, in pixels.
    pub fn size(&self) -> Result<(u32, u32), String> {
        let extent = self.capabilities()?.current_extent;
        // A window whose size is not fixed reports the largest extent there.
        if extent.width != u32::MAX && extent.height != u32::MAX {
            return Ok((extent.width, extent.height));
        }
        // SAFETY: the window is alive for as long as the presenter is.
        Ok(unsafe { size(self.window.0) })
    }

    /// True while the queue still has a frame, and so cannot be given another.
    pub fn busy(&self) -> bool {
        self.held.is_some()
    }

    /// True when the surface changed since its swapchain was made. A picture for
    /// the size it has now is asked for by the next [`Presenter::present`].
    pub fn stale(&self) -> bool {
        self.stale
    }

    /// Hands the surface the picture of a frame the queue has finished drawing,
    /// and releases what the queue has finished copying. Returns true when the
    /// queue has no frame and can be given a new one. Nothing waits: a picture
    /// that is not ready stays for a later call.
    pub fn settle(&mut self) -> Result<bool, String> {
        let held = self.held.take();
        let Some(held) = held else { return Ok(true) };
        // SAFETY: the fence belongs to the device, and nothing else waits for it.
        match unsafe { self.renderer.device().wait_for_fences(&[held.fence], true, 0) } {
            Err(vk::Result::TIMEOUT) => {
                self.held = Some(held);
                return Ok(false);
            }
            Err(error) => return Err(format!("Vulkan: {error:?}")),
            Ok(()) => {}
        }
        match held.waiting {
            // The picture is with the surface, or on its way: the storage is released.
            Some(Waiting::Copied) | None => Ok(true),
            Some(Waiting::Exchanging { width, height, words }) => {
                if !self.fits(width, height) {
                    // The surface has another size now. The picture is given up,
                    // and the screen is drawn again there.
                    self.stale = true;
                    return Ok(true);
                }
                // When the surface gives no image now, the picture stays in its
                // storage and is offered again on the next call. After the copy,
                // the storage is kept until the queue has finished with it.
                let (held, _) = self.copy(held, words)?;
                self.held = Some(held);
                Ok(false)
            }
        }
    }

    /// Gives a frame of `width` by `height` pixels to the queue, which draws it
    /// and presents it on the surface. The swapchain is made again first when
    /// the surface has another size. Nothing waits for the queue: a picture is
    /// handed to the surface by this call or by a later [`Presenter::settle`].
    pub fn present(&mut self, source: &Source<'_>, width: u32, height: u32) -> Result<Outcome, String> {
        if width == 0 || height == 0 {
            return Err("the surface has no size to draw to".into());
        }
        let (x, y) = (width.div_ceil(8), height.div_ceil(8));
        let [max_x, max_y, _] = self.renderer.limits().max_compute_work_group_count;
        if x > max_x || y > max_y {
            return Err("Vulkan dispatch too large".into());
        }
        if self.held.is_some() {
            // The last frame is still with the queue. It is released by `settle`,
            // and this is called again.
            return Ok(Outcome::Busy);
        }
        if !self.fits(width, height) {
            self.make_chain()?;
            self.stale = false;
            // The surface changed size again before the swapchain was made.
            if !self.fits(width, height) {
                return Ok(Outcome::Busy);
            }
        }
        let words = pack(source, width, height, self.renderer.limits().max_storage_buffer_range)?;
        let pixels = u64::from(width) * u64::from(height) * 4;
        let storage = self.renderer.storage(words.len() as u64 * 4 + pixels)?;
        let device = self.renderer.device().clone();
        // SAFETY: the device is alive while the fence is used and destroyed.
        let fence = unsafe { device.create_fence(&vk::FenceCreateInfo::default(), None) }.map_err(|e| format!("Vulkan could not make a fence: {e:?}"))?;
        let mut held = Held { storage, fence, waiting: None };
        let chain = self.chain.as_ref().expect("the swapchain was made for the size of the frame");
        // The shader writes pixels that the copy reads, or the processor
        // changes them first.
        let then = if chain.swap { (vk::AccessFlags::HOST_READ, vk::PipelineStageFlags::HOST) } else { (vk::AccessFlags::TRANSFER_READ, vk::PipelineStageFlags::TRANSFER) };
        if source.records.is_empty() {
            // A screen with no records shows transparent black, which is
            // what a buffer of zero bytes presents.
            held.storage.clear();
            let written = vk::MemoryBarrier::default().src_access_mask(vk::AccessFlags::TRANSFER_WRITE).dst_access_mask(then.0);
            // SAFETY: the command buffer of the storage is begun, and the barrier is recorded into it.
            unsafe { device.cmd_pipeline_barrier(held.storage.command, vk::PipelineStageFlags::TRANSFER, then.1, vk::DependencyFlags::empty(), &[written], &[], &[]) };
        } else {
            held.storage.write(&words)?;
            self.renderer.compute(&held.storage, x, y, then);
        }
        if chain.swap {
            // The queue draws now. The processor changes the pixels when it has
            // finished, and a later call copies them to an image.
            held.storage.submit(held.storage.command, self.renderer.queue(), vk::Semaphore::null(), vk::Semaphore::null(), held.fence)?;
            held.waiting = Some(Waiting::Exchanging { width, height, words: words.len() });
            self.held = Some(held);
            return Ok(Outcome::Submitted);
        }
        // The copy is recorded after the drawing, and the queue is given both
        // together. The surface may give no image now: nothing was submitted,
        // and the frame is given again.
        let (held, copied) = self.copy(held, words.len())?;
        if !copied {
            return Ok(Outcome::Busy);
        }
        self.held = Some(held);
        Ok(Outcome::Submitted)
    }

    /// True when the swapchain was made for a size the surface still has.
    fn fits(&self, width: u32, height: u32) -> bool {
        !self.stale && self.chain.as_ref().is_some_and(|chain| chain.extent.width == width && chain.extent.height == height)
    }

    fn capabilities(&self) -> Result<vk::SurfaceCapabilitiesKHR, String> {
        // SAFETY: the surface and the device are those of this presenter.
        unsafe {
            self.surface
                .get_physical_device_surface_capabilities(self.renderer.physical(), self.handle)
                .map_err(|e| format!("Vulkan could not read the surface: {e:?}"))
        }
    }

    /// Makes the swapchain for the size the surface has now. No frame may be
    /// with the queue: the caller sees to it that the last one was released.
    fn make_chain(&mut self) -> Result<(), String> {
        let capabilities = self.capabilities()?;
        // SAFETY: the surface is valid, and the commands of the last frame
        // finished before the swapchain they used is destroyed.
        unsafe {
            let device = self.renderer.device();
            if let Some(chain) = self.chain.take() {
                self.swapchain.destroy_swapchain(chain.handle, None);
                device.destroy_semaphore(chain.available, None);
                device.destroy_semaphore(chain.copied, None);
            }
            let formats = self
                .surface
                .get_physical_device_surface_formats(self.renderer.physical(), self.handle)
                .map_err(|e| format!("Vulkan could not read the formats of the surface: {e:?}"))?;
            // A pixel of the picture is blue, green, red and an unused byte, as
            // the painter of the processor writes it and Metal presents it. A
            // surface that takes it as it is is used directly. A surface that
            // takes only red, green, blue and alpha in that order is served by
            // exchanging the two bytes on the processor after the shader drew.
            let direct = formats.iter().find(|format| matches!(format.format, vk::Format::B8G8R8A8_UNORM | vk::Format::B8G8R8A8_SRGB));
            let swapped = formats.iter().find(|format| matches!(format.format, vk::Format::R8G8B8A8_UNORM | vk::Format::R8G8B8A8_SRGB));
            let offered: Vec<String> = formats.iter().map(|format| format.format.as_raw().to_string()).collect();
            let (format, swap) = match (direct, swapped) {
                (Some(format), _) => (format, false),
                (None, Some(format)) => (format, true),
                (None, None) => return Err(format!("the surface of this window takes no picture of blue, green, red and an unused byte, and none of red, green, blue and alpha; it offers {offered:?}")),
            };
            let extent = capabilities.current_extent;
            let extent = if extent.width == u32::MAX || extent.height == u32::MAX {
                let (width, height) = size(self.window.0);
                vk::Extent2D { width, height }
            } else {
                extent
            };
            // One image more than the surface needs at least, so that one can
            // be drawn while another is on the screen.
            let mut count = capabilities.min_image_count + 1;
            if capabilities.max_image_count > 0 && count > capabilities.max_image_count {
                count = capabilities.max_image_count;
            }
            // Every pixel is opaque: the shader writes 255 in the fourth byte of
            // a pixel it draws, and the exchange on the processor sets it. An
            // opaque surface is preferred, and one that blends with alpha takes
            // an opaque pixel the same way.
            let alpha = [
                vk::CompositeAlphaFlagsKHR::OPAQUE,
                vk::CompositeAlphaFlagsKHR::PRE_MULTIPLIED,
                vk::CompositeAlphaFlagsKHR::POST_MULTIPLIED,
                vk::CompositeAlphaFlagsKHR::INHERIT,
            ]
            .into_iter()
            .find(|mode| capabilities.supported_composite_alpha.contains(*mode))
            .ok_or("the surface of this window takes no way of composing a picture with the window")?;
            let info = vk::SwapchainCreateInfoKHR::default()
                .surface(self.handle)
                .min_image_count(count)
                .image_format(format.format)
                .image_color_space(format.color_space)
                .image_extent(extent)
                .image_array_layers(1)
                .image_usage(vk::ImageUsageFlags::TRANSFER_DST)
                .pre_transform(capabilities.current_transform)
                .composite_alpha(alpha)
                .present_mode(vk::PresentModeKHR::FIFO)
                .clipped(true);
            let handle = self.swapchain.create_swapchain(&info, None).map_err(|e| format!("Vulkan could not make a swapchain for the surface: {e:?}"))?;
            let images = self.swapchain.get_swapchain_images(handle).map_err(|e| format!("Vulkan could not read the images of the swapchain: {e:?}"))?;
            let semaphore = || device.create_semaphore(&vk::SemaphoreCreateInfo::default(), None);
            let (available, copied) = match (semaphore(), semaphore()) {
                (Ok(available), Ok(copied)) => (available, copied),
                (available, copied) => {
                    if let Ok(available) = available {
                        device.destroy_semaphore(available, None);
                    }
                    if let Ok(copied) = copied {
                        device.destroy_semaphore(copied, None);
                    }
                    self.swapchain.destroy_swapchain(handle, None);
                    return Err("Vulkan could not make the semaphores of the swapchain".into());
                }
            };
            self.chain = Some(Chain { handle, images, extent, available, copied, swap });
        }
        Ok(())
    }

    /// Asks the surface for an image of the swapchain to copy a picture to, and
    /// gives its index in the swapchain with it. It is ready to be written when
    /// `chain.available` is signalled, which the copy waits for. `None` when the
    /// surface gives no image without waiting: the picture is asked for again
    /// on the next call.
    fn acquire(&mut self) -> Result<Option<(u32, vk::Image)>, String> {
        let chain = self.chain.as_ref().expect("the swapchain was made for the size of the picture");
        // SAFETY: the swapchain is one of this presenter and of the device, no
        // other call holds an image of it, and the semaphore is unsignalled:
        // the last copy that waited for it has finished.
        unsafe {
            match self.swapchain.acquire_next_image(chain.handle, 0, chain.available, vk::Fence::null()) {
                Ok((index, false)) => Ok(chain.images.get(index as usize).map(|image| (index, *image))),
                // The picture is still copied to the image the surface gave. The
                // swapchain is made again for the size the surface has now.
                Ok((index, true)) => {
                    self.stale = true;
                    Ok(chain.images.get(index as usize).map(|image| (index, *image)))
                }
                Err(vk::Result::TIMEOUT | vk::Result::NOT_READY) => Ok(None),
                Err(vk::Result::ERROR_OUT_OF_DATE_KHR) => {
                    self.stale = true;
                    Ok(None)
                }
                Err(error) => Err(format!("Vulkan could not give an image to copy the picture to: {error:?}")),
            }
        }
    }

    /// Copies the picture in the storage of `held` into an image of the
    /// swapchain and hands the image to the surface. The storage is kept in
    /// the frame until the queue has finished the copy. `words` is the number of
    /// words the input of the frame takes, after which its pixels start.
    ///
    /// The drawing is in the command buffer the frame began when the frame was
    /// not submitted yet, and the copy joins it in one submission. After a
    /// submission of the drawing alone, the copy is recorded in the second
    /// command buffer of the storage.
    fn copy(&mut self, mut held: Held, words: usize) -> Result<(Held, bool), String> {
        let Some((index, image)) = self.acquire()? else { return Ok((held, false)) };
        let chain = self.chain.as_ref().expect("the swapchain of the image");
        let (width, height) = (chain.extent.width, chain.extent.height);
        let device = self.renderer.device().clone();
        if chain.swap {
            // The queue has finished drawing, and its pixels are in the storage.
            // The processor puts them in the order the surface takes.
            held.storage.swap_red_and_blue(words * 4, width as usize * height as usize)?;
        }
        let command = if held.waiting.is_some() {
            // The fence was signalled by the drawing, and is used again for the copy.
            // SAFETY: the fence belongs to the device and nothing waits for it.
            unsafe { device.reset_fences(&[held.fence]) }.map_err(|e| format!("Vulkan: {e:?}"))?;
            held.storage.begin_again()?
        } else {
            held.storage.command
        };
        let color = vk::ImageSubresourceRange::default().aspect_mask(vk::ImageAspectFlags::COLOR).level_count(1).layer_count(1);
        let to_copy = vk::ImageMemoryBarrier::default()
            .image(image)
            .old_layout(vk::ImageLayout::UNDEFINED)
            .new_layout(vk::ImageLayout::TRANSFER_DST_OPTIMAL)
            .src_queue_family_index(vk::QUEUE_FAMILY_IGNORED)
            .dst_queue_family_index(vk::QUEUE_FAMILY_IGNORED)
            .subresource_range(color);
        let copy = vk::BufferImageCopy::default()
            .buffer_offset(words as u64 * 4)
            .buffer_row_length(width)
            .buffer_image_height(height)
            .image_subresource(vk::ImageSubresourceLayers::default().aspect_mask(vk::ImageAspectFlags::COLOR).layer_count(1))
            .image_extent(vk::Extent3D { width, height, depth: 1 });
        let to_present = vk::ImageMemoryBarrier::default()
            .image(image)
            .src_access_mask(vk::AccessFlags::TRANSFER_WRITE)
            .old_layout(vk::ImageLayout::TRANSFER_DST_OPTIMAL)
            .new_layout(vk::ImageLayout::PRESENT_SRC_KHR)
            .src_queue_family_index(vk::QUEUE_FAMILY_IGNORED)
            .dst_queue_family_index(vk::QUEUE_FAMILY_IGNORED)
            .subresource_range(color);
        // SAFETY: the command buffer is begun, the image is the one the surface
        // just gave and nothing else uses it, and the storage holds the picture.
        unsafe {
            device.cmd_pipeline_barrier(command, vk::PipelineStageFlags::TRANSFER, vk::PipelineStageFlags::TRANSFER, vk::DependencyFlags::empty(), &[], &[], &[to_copy]);
            device.cmd_copy_buffer_to_image(command, held.storage.buffer, image, vk::ImageLayout::TRANSFER_DST_OPTIMAL, &[copy]);
            device.cmd_pipeline_barrier(command, vk::PipelineStageFlags::TRANSFER, vk::PipelineStageFlags::BOTTOM_OF_PIPE, vk::DependencyFlags::empty(), &[], &[], &[to_present]);
        }
        // The queue waits for the image to be ready before the copy, and
        // signals the semaphore the presentation waits for.
        held.storage.submit(command, self.renderer.queue(), chain.available, chain.copied, held.fence)?;
        let waits = [chain.copied];
        let swapchains = [chain.handle];
        let indices = [index];
        let presented = vk::PresentInfoKHR::default().wait_semaphores(&waits).swapchains(&swapchains).image_indices(&indices);
        // SAFETY: the submission just made signals the semaphore, and the image is the one the surface gave.
        let shown = unsafe { self.swapchain.queue_present(self.renderer.queue(), &presented) };
        match shown {
            Ok(false) => {}
            // The surface has another size now. The swapchain is made again for
            // it, and the screen is drawn again there.
            Ok(true) | Err(vk::Result::ERROR_OUT_OF_DATE_KHR | vk::Result::SUBOPTIMAL_KHR) => self.stale = true,
            Err(error) => {
                // The copy may still be running, so the storage is kept until it is finished. The presentation did not wait for the semaphore, which stays signalled: the swapchain is made again with new semaphores before another picture is shown.
                held.waiting = Some(Waiting::Copied);
                self.held = Some(held);
                self.stale = true;
                return Err(format!("Vulkan could not show the picture: {error:?}"));
            }
        }
        held.waiting = Some(Waiting::Copied);
        Ok((held, true))
    }
}
