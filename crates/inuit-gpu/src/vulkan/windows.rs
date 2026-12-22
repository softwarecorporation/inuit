//! Present the compute buffer directly to a Win32 swapchain. The window
//! thread owns the surface and submits at most one unfinished copy.

use super::{Instance, Output, Renderer, Result, Source, Storage, error, pack};
use ash::{khr, vk};
use std::sync::Arc;

struct Chain {
    handle: vk::SwapchainKHR,
    extent: vk::Extent2D,
    images: Vec<vk::Image>,
    // The submission fence does not cover presentation. Reacquiring the
    // same image is what makes its presentation semaphore safe to signal.
    copied: Vec<vk::Semaphore>,
}

/// A Vulkan presentation target tied to one HWND.
pub struct Presenter {
    renderer: Renderer,
    surface: khr::surface::Instance,
    handle: vk::SurfaceKHR,
    swapchain: khr::swapchain::Device,
    chain: Option<Chain>,
    available: vk::Semaphore,
    fence: vk::Fence,
    pending: Option<Storage>,
}

impl Presenter {
    /// # Safety
    /// `hwnd` must be a live window of `hinstance` on the calling thread.
    /// Keep it alive and use this presenter only there until dropped.
    pub unsafe fn new(hinstance: isize, hwnd: isize) -> Result<Self> {
        let required = [khr::surface::NAME, khr::win32_surface::NAME];
        let instance = Arc::new(Instance::with(&required)?);
        // SAFETY: check extension support before calling extension functions.
        // The renderer retains the instance until after surface destruction.
        unsafe {
            let extensions = instance
                .entry
                .enumerate_instance_extension_properties(None)
                .map_err(error)?;
            if !required.iter().all(|name| {
                extensions
                    .iter()
                    .any(|e| e.extension_name_as_c_str() == Ok(*name))
            }) {
                return Err("no Vulkan Win32 surface support".into());
            }
            let surface = khr::surface::Instance::new(&instance.entry, &instance.raw);
            let win32 = khr::win32_surface::Instance::new(&instance.entry, &instance.raw);
            let info = vk::Win32SurfaceCreateInfoKHR::default()
                .hinstance(hinstance)
                .hwnd(hwnd);
            let handle = win32.create_win32_surface(&info, None).map_err(error)?;
            let supports = |physical, family| {
                let extensions = instance
                    .raw
                    .enumerate_device_extension_properties(physical)
                    .map_err(error)?;
                if !extensions
                    .iter()
                    .any(|e| e.extension_name_as_c_str() == Ok(khr::swapchain::NAME))
                {
                    return Ok(false);
                }
                surface
                    .get_physical_device_surface_support(physical, family, handle)
                    .map_err(error)
            };
            let renderer = Renderer::on(instance.clone(), &supports, &[khr::swapchain::NAME])
                .inspect_err(|_| surface.destroy_surface(handle, None))?;
            let swapchain = khr::swapchain::Device::new(&instance.raw, &renderer.device);
            let mut target = Self {
                renderer,
                surface,
                handle,
                swapchain,
                chain: None,
                pending: None,
                available: vk::Semaphore::null(),
                fence: vk::Fence::null(),
            };
            let device = &target.renderer.device;
            target.available = device
                .create_semaphore(&vk::SemaphoreCreateInfo::default(), None)
                .map_err(error)?;
            target.fence = device
                .create_fence(&vk::FenceCreateInfo::default(), None)
                .map_err(error)?;
            Ok(target)
        }
    }

    fn release_chain(&mut self) {
        if let Some(chain) = self.chain.take() {
            // SAFETY: no other thread can submit. Drain presentation as well
            // as the copy before releasing an old size or closing the window.
            unsafe {
                let device = &self.renderer.device;
                let _ = device.device_wait_idle();
                self.pending = None;
                for copied in chain.copied {
                    device.destroy_semaphore(copied, None);
                }
                self.swapchain.destroy_swapchain(chain.handle, None);
            }
        }
    }

    fn resize(&mut self, extent: vk::Extent2D) -> Result<bool> {
        if self
            .chain
            .as_ref()
            .is_some_and(|chain| chain.extent == extent)
        {
            return Ok(true);
        }
        self.release_chain();
        let physical = self.renderer.physical;
        // SAFETY: this device supports the live surface. Install the chain
        // before creating its per-image resources so Drop covers partial setup.
        unsafe {
            let caps = self
                .surface
                .get_physical_device_surface_capabilities(physical, self.handle)
                .map_err(error)?;
            if caps.current_extent != extent {
                return Ok(false);
            }
            if !caps
                .supported_usage_flags
                .contains(vk::ImageUsageFlags::TRANSFER_DST)
                || !caps
                    .supported_composite_alpha
                    .contains(vk::CompositeAlphaFlagsKHR::OPAQUE)
                || !caps
                    .supported_transforms
                    .contains(vk::SurfaceTransformFlagsKHR::IDENTITY)
            {
                return Err("surface cannot accept an opaque Win32 transfer".into());
            }
            let format = self
                .surface
                .get_physical_device_surface_formats(physical, self.handle)
                .map_err(error)?
                .into_iter()
                .find(|f| {
                    matches!(
                        f.format,
                        vk::Format::B8G8R8A8_UNORM | vk::Format::B8G8R8A8_SRGB
                    ) && f.color_space == vk::ColorSpaceKHR::SRGB_NONLINEAR
                })
                .ok_or("no BGRA swapchain format")?;
            let mut count = caps.min_image_count + 1;
            if caps.max_image_count != 0 {
                count = count.min(caps.max_image_count);
            }
            let info = vk::SwapchainCreateInfoKHR::default()
                .surface(self.handle)
                .min_image_count(count)
                .image_format(format.format)
                .image_color_space(format.color_space)
                .image_extent(extent)
                .image_array_layers(1)
                .image_usage(vk::ImageUsageFlags::TRANSFER_DST)
                .pre_transform(vk::SurfaceTransformFlagsKHR::IDENTITY)
                .composite_alpha(vk::CompositeAlphaFlagsKHR::OPAQUE)
                .present_mode(vk::PresentModeKHR::FIFO)
                .clipped(true);
            let handle = match self.swapchain.create_swapchain(&info, None) {
                Ok(handle) => handle,
                Err(vk::Result::ERROR_OUT_OF_DATE_KHR) => return Ok(false),
                Err(e) => return Err(error(e)),
            };
            let chain = self.chain.insert(Chain {
                handle,
                extent,
                images: Vec::new(),
                copied: Vec::new(),
            });
            chain.images = self.swapchain.get_swapchain_images(handle).map_err(error)?;
            for _ in &chain.images {
                chain.copied.push(
                    self.renderer
                        .device
                        .create_semaphore(&vk::SemaphoreCreateInfo::default(), None)
                        .map_err(error)?,
                );
            }
        }
        Ok(true)
    }

    /// False requests a fresh frame after pumping the window queue. On error
    /// discard the presenter and paint the same borrowed source to memory.
    pub fn present(&mut self, source: &Source<'_>, width: u32, height: u32) -> Result<bool> {
        let extent = vk::Extent2D { width, height };
        if width == 0 || height == 0 || !self.resize(extent)? {
            return Ok(false);
        }
        let renderer = &self.renderer;
        let device = &renderer.device;
        let chain = self.chain.as_ref().ok_or("no swapchain")?;
        let (x, y) = (width.div_ceil(8), height.div_ceil(8));
        let [max_x, max_y, _] = renderer.limits.max_compute_work_group_count;
        if x > max_x || y > max_y {
            return Err("Vulkan dispatch too large".into());
        }
        let output = Output {
            width,
            height,
            transform: vk::SurfaceTransformFlagsKHR::IDENTITY,
        };
        // SAFETY: a pending frame owns the only submission using this fence
        // and acquisition semaphore. Poll rather than blocking the window loop.
        unsafe {
            if self.pending.is_some() {
                if !device.get_fence_status(self.fence).map_err(error)? {
                    return Ok(false);
                }
                self.pending = None;
            }
            let (index, stale) = match self.swapchain.acquire_next_image(
                chain.handle,
                0,
                self.available,
                vk::Fence::null(),
            ) {
                Ok(image) => image,
                Err(vk::Result::NOT_READY | vk::Result::TIMEOUT) => return Ok(false),
                Err(vk::Result::ERROR_OUT_OF_DATE_KHR) => {
                    self.release_chain();
                    return Ok(false);
                }
                Err(e) => return Err(error(e)),
            };
            let frame = pack(source, output, renderer.limits.max_storage_buffer_range)?;
            let storage = renderer.storage(frame.bytes)?;
            storage.write(&frame.words)?;
            renderer.compute(
                &storage,
                &frame,
                x,
                y,
                (
                    vk::AccessFlags::TRANSFER_READ,
                    vk::PipelineStageFlags::TRANSFER,
                ),
            );
            let image = chain.images[index as usize];
            let copied = chain.copied[index as usize];
            let command = storage.command;
            let range = vk::ImageSubresourceRange::default()
                .aspect_mask(vk::ImageAspectFlags::COLOR)
                .level_count(1)
                .layer_count(1);
            let barrier = vk::ImageMemoryBarrier::default()
                .image(image)
                .subresource_range(range)
                .src_queue_family_index(vk::QUEUE_FAMILY_IGNORED)
                .dst_queue_family_index(vk::QUEUE_FAMILY_IGNORED);
            let transfer = vk::ImageLayout::TRANSFER_DST_OPTIMAL;
            let to_copy = barrier
                .old_layout(vk::ImageLayout::UNDEFINED)
                .new_layout(transfer)
                .dst_access_mask(vk::AccessFlags::TRANSFER_WRITE);
            let to_present = barrier
                .old_layout(transfer)
                .new_layout(vk::ImageLayout::PRESENT_SRC_KHR)
                .src_access_mask(vk::AccessFlags::TRANSFER_WRITE);
            let region = vk::BufferImageCopy::default()
                .buffer_offset(frame.words.len() as u64 * 4)
                .image_subresource(
                    vk::ImageSubresourceLayers::default()
                        .aspect_mask(vk::ImageAspectFlags::COLOR)
                        .layer_count(1),
                )
                .image_extent(vk::Extent3D {
                    width,
                    height,
                    depth: 1,
                });
            let stage = vk::PipelineStageFlags::TRANSFER;
            device.cmd_pipeline_barrier(
                command,
                stage,
                stage,
                vk::DependencyFlags::empty(),
                &[],
                &[],
                &[to_copy],
            );
            device.cmd_copy_buffer_to_image(command, storage.buffer, image, transfer, &[region]);
            device.cmd_pipeline_barrier(
                command,
                stage,
                vk::PipelineStageFlags::BOTTOM_OF_PIPE,
                vk::DependencyFlags::empty(),
                &[],
                &[],
                &[to_present],
            );
            // Resizing drains the queue and clears pending, but leaves the
            // fence signalled. Reset on both paths before the next submit.
            device.reset_fences(&[self.fence]).map_err(error)?;
            storage.submit(
                command,
                renderer.queue(),
                self.available,
                copied,
                self.fence,
            )?;
            self.pending = Some(storage);
            let waits = [copied];
            let chains = [chain.handle];
            let indices = [index];
            let info = vk::PresentInfoKHR::default()
                .wait_semaphores(&waits)
                .swapchains(&chains)
                .image_indices(&indices);
            match self.swapchain.queue_present(renderer.queue(), &info) {
                Ok(false) if !stale => Ok(true),
                Ok(_) | Err(vk::Result::ERROR_OUT_OF_DATE_KHR) => {
                    self.release_chain();
                    Ok(false)
                }
                Err(e) => Err(error(e)),
            }
        }
    }
}

impl Drop for Presenter {
    fn drop(&mut self) {
        self.release_chain();
        // SAFETY: all submissions have ended and the renderer still owns
        // the device and instance. Vulkan permits null handles on cleanup.
        unsafe {
            self.renderer.device.destroy_fence(self.fence, None);
            self.renderer.device.destroy_semaphore(self.available, None);
            self.surface.destroy_surface(self.handle, None);
        }
    }
}
