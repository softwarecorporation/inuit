//! Offscreen Vulkan 1.0 renderer. Each invocation owns one pixel, so records
//! blend in scene order without atomics or a barrier between draws.

use crate::{Picture, Source};
use ash::{Entry, vk};
use core::ffi::{c_char, CStr};
use inuit_scene::op;
use std::io::Cursor;

#[cfg(windows)]
pub mod windows;

type Result<T> = std::result::Result<T, String>;
const TOO_LARGE: &str = "frame exceeds the Vulkan storage buffer limit";

/// Layout and input stay in view coordinates. Only the final pixel store
/// addresses the pre-transformed image promised to the compositor.
#[derive(Clone, Copy, PartialEq, Eq)]
pub(crate) struct Output {
    pub width: u32,
    pub height: u32,
    pub transform: vk::SurfaceTransformFlagsKHR,
}

impl Output {
    pub fn extent(self) -> vk::Extent2D {
        use vk::SurfaceTransformFlagsKHR as T;
        let Self { width, height, transform } = self;
        match transform {
            T::ROTATE_90 | T::ROTATE_270 | T::HORIZONTAL_MIRROR_ROTATE_90 | T::HORIZONTAL_MIRROR_ROTATE_270 => {
                vk::Extent2D { width: height, height: width }
            }
            _ => vk::Extent2D { width, height },
        }
    }

    // Word offset of the top left pixel, then steps right and down. Negative
    // steps wrap in the shader's unsigned arithmetic. Vulkan mirrors first.
    fn addressing(self) -> [u32; 3] {
        use vk::SurfaceTransformFlagsKHR as T;
        let stride = self.extent().width;
        let right = stride.saturating_sub(1);
        let bottom = self.extent().height.saturating_sub(1) * stride;
        let last = bottom + right;
        match self.transform {
            T::ROTATE_90 => [right, stride, u32::MAX],
            T::ROTATE_180 => [last, u32::MAX, stride.wrapping_neg()],
            T::ROTATE_270 => [bottom, stride.wrapping_neg(), 1],
            T::HORIZONTAL_MIRROR => [right, u32::MAX, stride],
            T::HORIZONTAL_MIRROR_ROTATE_90 => [last, stride.wrapping_neg(), u32::MAX],
            T::HORIZONTAL_MIRROR_ROTATE_180 => [bottom, 1, stride.wrapping_neg()],
            T::HORIZONTAL_MIRROR_ROTATE_270 => [0, stride, 1],
            _ => [0, 1, stride],
        }
    }
}

pub(crate) struct Frame {
    /// Header, records, page directory and contents, then output addressing.
    /// The output pixels immediately follow, even when there is scratch space.
    pub(crate) words: Vec<u32>,
    pub(crate) bytes: u64,
    // Paint: [0, first, stop, restored depth, eight begin offsets].
    // Filter: [1 (horizontal) or 2 (vertical), radius, left, top, right, bottom, ...].
    pub(crate) passes: Vec<[u32; 12]>,
}

pub(crate) fn pack(source: &Source<'_>, output: Output, limit: u32) -> Result<Frame> {
    crate::validate_effects(source.records)?;
    let (draws, _) = inuit_scene::split_effects(source.records);
    let Output { width, height, .. } = output;
    let count = u64::from(width) * u64::from(height);
    let mut capacity = u64::from(limit / 4).checked_sub(count + 3).ok_or(TOO_LARGE)?;
    let effects = 7 + draws.len() * 16;
    let table = 7 + source.records.len() * 16;
    if table as u64 > capacity {
        return Err(TOO_LARGE.into());
    }
    // Pause just before each filtered END. The next paint dispatch resumes
    // with the same open groups and pops the filtered layer in scene order.
    let mut passes = Vec::new();
    let mut paint = [0; 12];
    paint[1] = 7;
    let mut begins = [0; 8];
    let mut depth = 0;
    let mut saved = 0;
    let mut mask_count = 0;
    let mut sparse = false;
    let mut picture_count = 0;
    for (i, draw) in draws.iter().enumerate() {
        match draw.operation() {
            // Keep page numbers intact. The shader skips out-of-range pages.
            op::BLIT if (draw.extra as usize) < source.masks.len() => {
                sparse |= draw.extra as usize > mask_count;
                mask_count = mask_count.max(draw.extra as usize + 1);
            }
            op::IMAGE if (draw.extra as usize) < source.pictures.len() => {
                sparse |= draw.extra as usize > picture_count;
                picture_count = picture_count.max(draw.extra as usize + 1);
            }
            op::BEGIN => {
                begins[depth] = 7 + i as u32 * 16;
                depth += 1;
            }
            op::END => {
                let begin = &draws[((begins[depth - 1] - 7) / 16) as usize];
                if begin.extra != 0 {
                    saved = saved.max(depth);
                    let stop = 7 + i as u32 * 16;
                    paint[2] = stop;
                    passes.push(paint);
                    let mut filter = [0; 12];
                    filter[1] = begin.extra;
                    // Under a transform even an ordinary group's clip is local.
                    // Filter the full device layer before applying that clip.
                    let transformed = begins[..depth].iter().any(|&offset| {
                        draws[((offset - 7) / 16) as usize].color == 2
                    });
                    let bounds = if transformed {
                        [0, 0, width, height]
                    } else {
                        crate::blur_bounds(begin.rect, width, height)
                    };
                    filter[2..6].copy_from_slice(&bounds);
                    for axis in [1, 2, 1, 2, 1, 2] {
                        filter[0] = axis;
                        passes.push(filter);
                    }
                    paint[1] = stop;
                    paint[3] = depth as u32;
                    paint[4..].copy_from_slice(&begins);
                }
                depth -= 1;
            }
            _ => {}
        }
    }
    // The output doubles as horizontal temporary storage. Siblings reuse
    // the pass parameters, vertical surface and saved parent surfaces.
    let scratch = if saved == 0 {
        0
    } else {
        paint[2] = effects as u32;
        passes.push(paint);
        12 + count * (1 + saved as u64)
    };
    capacity = capacity.checked_sub(scratch).ok_or(TOO_LARGE)?;
    let capacity = capacity as usize;
    let data = table + (mask_count + picture_count) * 3;
    if data > capacity {
        return Err(TOO_LARGE.into());
    }
    // In-order draws prove the pages are dense without allocating flags.
    // Decoded pictures may remain in the host long after their last draw.
    let mut used = Vec::new();
    if sparse {
        used.resize(mask_count + picture_count, false);
        let (masks, pictures) = used.split_at_mut(mask_count);
        for draw in draws {
            let slot = match draw.operation() {
                op::BLIT => masks.get_mut(draw.extra as usize),
                op::IMAGE => pictures.get_mut(draw.extra as usize),
                _ => continue,
            };
            if let Some(slot) = slot {
                *slot = true;
            }
        }
    }
    let (masks, unused) = source.masks.split_at(mask_count);
    if unused.iter().any(|p| u64::from(p.width) * u64::from(p.height) > p.pixels.len() as u64) {
        return Err("truncated Vulkan page".into());
    }
    let (pictures, unused) = source.pictures.split_at(picture_count);
    if unused.iter().any(|p| u64::from(p.width) * u64::from(p.height) > (p.pixels.len() / 4) as u64) {
        return Err("truncated Vulkan page".into());
    }
    let masks = masks.iter().map(|p| (p.width, p.height, p.pixels, true));
    let pictures = pictures.iter().map(|p| (p.width, p.height, p.pixels, false));
    let pages = masks.chain(pictures);
    // Check the borrowed pages before reserving their combined storage.
    let mut end = data;
    for (i, (w, h, bytes, mask)) in pages.clone().enumerate() {
        let pixels = u64::from(w) * u64::from(h);
        let len = match (used.get(i), mask) {
            (Some(false), _) => 0,
            (_, true) => pixels.div_ceil(4),
            (_, false) => pixels,
        };
        if len > (capacity - end) as u64 {
            return Err(TOO_LARGE.into());
        }
        let available = if mask { bytes.len() } else { bytes.len() / 4 };
        if pixels > available as u64 {
            return Err("truncated Vulkan page".into());
        }
        end += len as usize;
    }
    let mut words = Vec::with_capacity(end + 3);
    words.extend_from_slice(&[
        width,
        height,
        table as u32,
        mask_count as u32,
        picture_count as u32,
        0,
        effects as u32,
    ]);
    // DrawRecord is repr(C), 16 initialized 32-bit fields with no padding.
    let records =
        unsafe { std::slice::from_raw_parts(source.records.as_ptr().cast::<u32>(), table - 7) };
    words.extend_from_slice(records);
    words.resize(data, 0);
    for (i, (w, h, bytes, mask)) in pages.enumerate() {
        if used.get(i) == Some(&false) {
            continue; // Leave the directory entry zeroed without renumbering later pages.
        }
        let pixels = w as usize * h as usize;
        let at = table + i * 3;
        let base = words.len() as u32;
        words[at..at + 3].copy_from_slice(&[w, h, base]);
        if mask {
            let (full, tail) = bytes[..pixels].as_chunks::<4>();
            words.extend(full.iter().copied().map(u32::from_le_bytes));
            if !tail.is_empty() {
                let mut last = [0; 4];
                last[..tail.len()].copy_from_slice(tail);
                words.push(u32::from_le_bytes(last));
            }
        } else {
            let (rgba, _) = bytes[..pixels * 4].as_chunks::<4>();
            words.extend(rgba.iter().copied().map(u32::from_be_bytes));
        }
    }
    // A byte-sized Vulkan range fits in 30 bits when addressed in words.
    words[5] = words.len() as u32 | if saved == 0 { 0 } else { 1 << 31 };
    words.extend_from_slice(&output.addressing());
    let bytes = (words.len() as u64 + count + scratch) * 4;
    Ok(Frame { words, bytes, passes })
}

pub(crate) struct Instance {
    /// Read only on Android, where a surface is made on the instance.
    #[cfg_attr(not(target_os = "android"), allow(dead_code))]
    pub(crate) entry: Entry,
    pub(crate) raw: ash::Instance,
}

impl Drop for Instance {
    fn drop(&mut self) {
        unsafe { self.raw.destroy_instance(None) }
    }
}

impl Instance {
    /// An instance that enables `extensions` on top of the extensions for
    /// portability and for the properties of a device, where the loader has them.
    pub(crate) fn with(extensions: &[&CStr]) -> Result<Self> {
        // The entry outlives the instance and the instance outlives the device.
        unsafe {
            let entry = Entry::load();
            #[cfg(target_os = "macos")]
            let entry = entry.or_else(|_| Entry::load_from("libMoltenVK.dylib"));
            let entry = entry.map_err(|e| format!("Vulkan loader unavailable: {e}"))?;
            let mut info = vk::InstanceCreateInfo::default();
            let portability = ash::khr::portability_enumeration::NAME;
            let properties = ash::khr::get_physical_device_properties2::NAME;
            let available = entry
                .enumerate_instance_extension_properties(None)
                .map_err(error)?;
            let mut enabled = Vec::new();
            for name in extensions.iter().copied().chain([portability, properties]) {
                if available
                    .iter()
                    .any(|e| e.extension_name_as_c_str() == Ok(name))
                {
                    enabled.push(name.as_ptr());
                }
            }
            if enabled.contains(&portability.as_ptr()) {
                info = info.flags(vk::InstanceCreateFlags::ENUMERATE_PORTABILITY_KHR);
            }
            info = info.enabled_extension_names(&enabled);
            let raw = entry.create_instance(&info, None).map_err(error)?;
            Ok(Self { entry, raw })
        }
    }
}

/// Owns one compute queue and its pipeline. Rendering waits for the queue.
pub struct Renderer {
    /// The instance is counted, so that a caller which made a surface on it
    /// can destroy that surface after the device is gone.
    _instance: std::sync::Arc<Instance>,
    /// Named only on Android, where the surface of a window is asked about it.
    #[cfg_attr(not(target_os = "android"), allow(dead_code))]
    physical: vk::PhysicalDevice,
    device: ash::Device,
    family: u32,
    limits: vk::PhysicalDeviceLimits,
    memory: vk::PhysicalDeviceMemoryProperties,
    set: vk::DescriptorSetLayout,
    layout: vk::PipelineLayout,
    pipeline: vk::Pipeline,
}

impl Drop for Renderer {
    fn drop(&mut self) {
        // Vulkan destroy calls accept null handles on partial construction.
        unsafe {
            self.device.destroy_pipeline(self.pipeline, None);
            self.device.destroy_pipeline_layout(self.layout, None);
            self.device.destroy_descriptor_set_layout(self.set, None);
            self.device.destroy_device(None);
        }
    }
}

fn error(e: vk::Result) -> String {
    format!("Vulkan: {e:?}")
}

fn compute_queue(
    devices: Vec<vk::PhysicalDevice>,
    families: impl Fn(vk::PhysicalDevice) -> Vec<vk::QueueFamilyProperties>,
    accepts: &dyn Fn(vk::PhysicalDevice, u32) -> Result<bool>,
) -> Option<(vk::PhysicalDevice, u32)> {
    devices.into_iter().find_map(|device| {
        families(device).iter().enumerate().find_map(|(i, family)| {
            (family.queue_flags.contains(vk::QueueFlags::COMPUTE) && accepts(device, i as u32).unwrap_or(false))
                .then_some((device, i as u32))
        })
    })
}

#[cfg(target_os = "linux")]
fn desktop_device(kind: vk::PhysicalDeviceType) -> bool {
    kind != vk::PhysicalDeviceType::CPU
}

impl Renderer {
    /// Internal to inuit-window. Explicit Vulkan callers may use CPU drivers.
    #[cfg(target_os = "linux")]
    #[doc(hidden)]
    pub fn for_desktop() -> Option<Self> {
        let instance = std::sync::Arc::new(Instance::with(&[]).ok()?);
        // SAFETY: each candidate belongs to this instance. Checking its type
        // needs no extensions. Skip CPU drivers before creating a device.
        unsafe {
            Self::on(instance.clone(), &|physical, _| {
                Ok(desktop_device(instance.raw.get_physical_device_properties(physical).device_type))
            }, &[]).ok()
        }
    }

    /// Load the system driver at run time so software drawing needs no loader.
    pub fn new() -> Result<Self> {
        // SAFETY: the instance has only the extensions the renderer names
        // itself, and no device is asked to present.
        unsafe { Self::on(std::sync::Arc::new(Instance::with(&[])?), &|_, _| Ok(true), &[]) }
    }

    /// The renderer on the first device with a queue family that computes and
    /// for which `presents` is true. Each extension of `device_extensions` is
    /// enabled on the device when the device has it.
    ///
    /// # Safety
    ///
    /// Every extension that `presents` needs must have been enabled on the
    /// instance, and every extension of `device_extensions` that is enabled
    /// must be one the caller may use.
    pub(crate) unsafe fn on(instance: std::sync::Arc<Instance>, presents: &dyn Fn(vk::PhysicalDevice, u32) -> Result<bool>, device_extensions: &[&CStr]) -> Result<Self> {
        let api = &instance.raw;
        // SAFETY: the instance is alive for the call, and each device is one it enumerated.
        let (physical, family) = unsafe {
            compute_queue(
                api.enumerate_physical_devices().map_err(error)?,
                |p| api.get_physical_device_queue_family_properties(p),
                presents,
            ).ok_or("no Vulkan compute queue")?
        };
        let queues = [vk::DeviceQueueCreateInfo::default()
            .queue_family_index(family)
            .queue_priorities(&[1.0])];
        let mut info = vk::DeviceCreateInfo::default().queue_create_infos(&queues);
        let subset = ash::khr::portability_subset::NAME;
        // SAFETY: the device is one the instance enumerated.
        let has = |name: &CStr| unsafe {
            api.enumerate_device_extension_properties(physical)
                .map(|found| found.iter().any(|e| e.extension_name_as_c_str() == Ok(name)))
                .unwrap_or(false)
        };
        let mut names: Vec<*const c_char> = Vec::new();
        // The shader declares SPV_KHR_storage_buffer_storage_class. Our
        // Vulkan 1.0 instance needs the device extension even on newer GPUs.
        #[cfg(windows)]
        {
            let storage = ash::khr::storage_buffer_storage_class::NAME;
            if !has(storage) {
                return Err("missing VK_KHR_storage_buffer_storage_class".into());
            }
            names.push(storage.as_ptr());
        }
        if has(subset) {
            names.push(subset.as_ptr());
        }
        for name in device_extensions {
            if has(name) {
                names.push(name.as_ptr());
            }
        }
        if !names.is_empty() {
            info = info.enabled_extension_names(&names);
        }
        let mut renderer = Self {
            physical,
            // SAFETY: the device is one the instance enumerated, and the
            // extensions enabled are those it reported.
            device: unsafe { api.create_device(physical, &info, None).map_err(error)? },
            limits: unsafe { api.get_physical_device_properties(physical).limits },
            memory: unsafe { api.get_physical_device_memory_properties(physical) },
            _instance: instance,
            family,
            set: vk::DescriptorSetLayout::null(),
            layout: vk::PipelineLayout::null(),
            pipeline: vk::Pipeline::null(),
        };
        renderer.create_pipeline().map_err(error)?;
        Ok(renderer)
    }

    #[cfg(target_os = "android")]
    /// The Vulkan instance, for the functions that are loaded from it.
    pub(crate) fn instance(&self) -> &ash::Instance {
        &self._instance.raw
    }

    #[cfg(target_os = "android")]
    /// The device the renderer draws with, in Vulkan and as the driver sees it.
    pub(crate) fn device(&self) -> &ash::Device {
        &self.device
    }

    #[cfg(target_os = "android")]
    pub(crate) fn physical(&self) -> vk::PhysicalDevice {
        self.physical
    }

    /// The queue this renderer submits to.
    pub(crate) fn queue(&self) -> vk::Queue {
        // SAFETY: the family is one of the device and the device has one queue of it.
        unsafe { self.device.get_device_queue(self.family, 0) }
    }

    #[cfg(target_os = "android")]
    /// The limits of the device this renderer draws with.
    pub(crate) fn limits(&self) -> &vk::PhysicalDeviceLimits {
        &self.limits
    }

    /// The storage buffer of one submission, which holds `bytes` bytes, with
    /// the descriptor set that names it and a command buffer that is begun.
    ///
    /// Every resource belongs to one submission: the buffer, its memory, the
    /// descriptor pool and the command pool are released together. The storage
    /// outlives the call that made it, because a caller keeps it until the queue
    /// has finished with it.
    pub(crate) fn storage(&self, bytes: u64) -> Result<Storage> {
        let d = &self.device;
        let info = vk::BufferCreateInfo::default()
            .size(bytes)
            .usage(vk::BufferUsageFlags::STORAGE_BUFFER | vk::BufferUsageFlags::TRANSFER_SRC | vk::BufferUsageFlags::TRANSFER_DST);
        // SAFETY: every call checks what the device gives back, and the
        // storage releases what was made even when a later call fails.
        unsafe {
            let mut storage = Storage {
                device: d.clone(),
                buffer: d.create_buffer(&info, None).map_err(error)?,
                memory: vk::DeviceMemory::null(),
                size: bytes,
                pool: vk::DescriptorPool::null(),
                set: vk::DescriptorSet::null(),
                commands: vk::CommandPool::null(),
                command: vk::CommandBuffer::null(),
                another: vk::CommandBuffer::null(),
            };
            let req = d.get_buffer_memory_requirements(storage.buffer);
            let flags = vk::MemoryPropertyFlags::HOST_VISIBLE | vk::MemoryPropertyFlags::HOST_COHERENT;
            let index = self
                .memory
                .memory_types_as_slice()
                .iter()
                .enumerate()
                .find(|(i, ty)| {
                    req.memory_type_bits & (1 << i) != 0 && ty.property_flags.contains(flags)
                })
                .map(|(i, _)| i as u32)
                .ok_or("the device has no memory that the processor can write")?;
            let alloc = vk::MemoryAllocateInfo::default()
                .allocation_size(req.size)
                .memory_type_index(index);
            storage.memory = d.allocate_memory(&alloc, None).map_err(error)?;
            d.bind_buffer_memory(storage.buffer, storage.memory, 0).map_err(error)?;

            let storage_kind = vk::DescriptorType::STORAGE_BUFFER;
            let sizes = [vk::DescriptorPoolSize {
                ty: storage_kind,
                descriptor_count: 1,
            }];
            storage.pool = d.create_descriptor_pool(
                &vk::DescriptorPoolCreateInfo::default()
                    .pool_sizes(&sizes)
                    .max_sets(1),
                None,
            ).map_err(error)?;
            storage.set = d.allocate_descriptor_sets(
                &vk::DescriptorSetAllocateInfo::default()
                    .descriptor_pool(storage.pool)
                    .set_layouts(&[self.set]),
            ).map_err(error)?[0];
            let buffers = [vk::DescriptorBufferInfo::default()
                .buffer(storage.buffer)
                .range(bytes)];
            d.update_descriptor_sets(
                &[vk::WriteDescriptorSet::default()
                    .dst_set(storage.set)
                    .descriptor_type(storage_kind)
                    .buffer_info(&buffers)],
                &[],
            );

            storage.commands = d.create_command_pool(
                &vk::CommandPoolCreateInfo::default().queue_family_index(self.family),
                None,
            ).map_err(error)?;
            let buffers = d.allocate_command_buffers(
                &vk::CommandBufferAllocateInfo::default()
                    .command_pool(storage.commands)
                    .command_buffer_count(2),
            ).map_err(error)?;
            storage.command = buffers[0];
            storage.another = buffers[1];
            d.begin_command_buffer(storage.command, &vk::CommandBufferBeginInfo::default()).map_err(error)?;
            Ok(storage)
        }
    }

    /// Records one dispatch without blur, otherwise alternating paint and box
    /// passes. The last barrier makes the output available to `then`.
    pub(crate) fn compute(&self, storage: &Storage, frame: &Frame, x: u32, y: u32, then: (vk::AccessFlags, vk::PipelineStageFlags)) {
        use vk::{AccessFlags as Access, PipelineStageFlags as Stage};
        let d = &self.device;
        // SAFETY: the storage is made, its descriptor set names its whole
        // buffer, and its command buffer is begun.
        unsafe {
            d.cmd_bind_pipeline(storage.command, vk::PipelineBindPoint::COMPUTE, self.pipeline);
            d.cmd_bind_descriptor_sets(
                storage.command,
                vk::PipelineBindPoint::COMPUTE,
                self.layout,
                0,
                &[storage.set],
                &[],
            );
            if frame.passes.is_empty() {
                d.cmd_dispatch(storage.command, x, y, 1);
            } else {
                let pixels = u64::from(frame.words[0]) * u64::from(frame.words[1]);
                let params = (frame.words.len() as u64 + pixels) * 4;
                for (i, pass) in frame.passes.iter().enumerate() {
                    if i != 0 {
                        // Finish reading the old parameters before replacing them,
                        // and publish the previous surface to the next dispatch.
                        let written = vk::MemoryBarrier::default()
                            .src_access_mask(Access::SHADER_WRITE)
                            .dst_access_mask(Access::SHADER_READ | Access::SHADER_WRITE);
                        d.cmd_pipeline_barrier(
                            storage.command, Stage::COMPUTE_SHADER, Stage::TRANSFER | Stage::COMPUTE_SHADER,
                            vk::DependencyFlags::empty(), &[written], &[], &[],
                        );
                    }
                    d.cmd_update_buffer(storage.command, storage.buffer, params, pass.map(u32::to_ne_bytes).as_flattened());
                    let updated = vk::MemoryBarrier::default()
                        .src_access_mask(Access::TRANSFER_WRITE)
                        .dst_access_mask(Access::SHADER_READ);
                    d.cmd_pipeline_barrier(
                        storage.command, Stage::TRANSFER, Stage::COMPUTE_SHADER,
                        vk::DependencyFlags::empty(), &[updated], &[], &[],
                    );
                    d.cmd_dispatch(storage.command, x, y, 1);
                }
            }
            let barrier = vk::MemoryBarrier::default()
                .src_access_mask(vk::AccessFlags::SHADER_WRITE)
                .dst_access_mask(then.0);
            d.cmd_pipeline_barrier(
                storage.command,
                vk::PipelineStageFlags::COMPUTE_SHADER,
                then.1,
                vk::DependencyFlags::empty(),
                &[barrier],
                &[],
                &[],
            );
        }
    }

    fn create_pipeline(&mut self) -> std::result::Result<(), vk::Result> {
        let code = ash::util::read_spv(&mut Cursor::new(include_bytes!(concat!(
            env!("OUT_DIR"),
            "/paint.spv"
        ))))
        .expect("build script emitted invalid SPIR-V");
        let bindings = [vk::DescriptorSetLayoutBinding::default()
            .descriptor_count(1)
            .descriptor_type(vk::DescriptorType::STORAGE_BUFFER)
            .stage_flags(vk::ShaderStageFlags::COMPUTE)];
        let d = &self.device;
        unsafe {
            self.set = d.create_descriptor_set_layout(
                &vk::DescriptorSetLayoutCreateInfo::default().bindings(&bindings),
                None,
            )?;
            self.layout = d.create_pipeline_layout(
                &vk::PipelineLayoutCreateInfo::default().set_layouts(&[self.set]),
                None,
            )?;
            let module =
                d.create_shader_module(&vk::ShaderModuleCreateInfo::default().code(&code), None)?;
            let stage = vk::PipelineShaderStageCreateInfo::default()
                .module(module)
                .name(c"main")
                .stage(vk::ShaderStageFlags::COMPUTE);
            let info = vk::ComputePipelineCreateInfo::default()
                .layout(self.layout)
                .stage(stage);
            let result = d.create_compute_pipelines(vk::PipelineCache::null(), &[info], None);
            d.destroy_shader_module(module, None);
            self.pipeline = result.map_err(|(pipelines, e)| {
                for pipeline in pipelines {
                    d.destroy_pipeline(pipeline, None);
                }
                e
            })?[0];
        }
        Ok(())
    }


    /// Return tightly packed BGRX rows. Exclusive access serializes queue submissions.
    pub fn render(&mut self, source: &Source<'_>, width: u32, height: u32) -> Result<Picture> {
        let (x, y) = (width.div_ceil(8), height.div_ceil(8));
        let [max_x, max_y, _] = self.limits.max_compute_work_group_count;
        if x > max_x || y > max_y {
            return Err("Vulkan dispatch too large".into());
        }
        let output = Output { width, height, transform: vk::SurfaceTransformFlagsKHR::IDENTITY };
        let frame = pack(source, output, self.limits.max_storage_buffer_range)?;
        let mut pixels = vec![0; width as usize * height as usize * 4];
        if !pixels.is_empty() && !source.records.is_empty() {
            let storage = self.storage(frame.bytes)?;
            storage.write(&frame.words)?;
            // The pixels can be read when the shader has written them.
            self.compute(&storage, &frame, x, y, (vk::AccessFlags::HOST_READ, vk::PipelineStageFlags::HOST));
            storage.finish(self.queue())?;
            storage.read(frame.words.len() * 4, &mut pixels)?;
        }
        Ok(Picture {
            width,
            height,
            pixels,
        })
    }
}

/// The resources of one submission: the storage buffer that holds a frame and
/// the pixels the shader writes after it, the descriptor set that names the
/// buffer and the command buffer that drives it.
pub(crate) struct Storage {
    device: ash::Device,
    /// The storage buffer, which the shader reads and writes.
    pub(crate) buffer: vk::Buffer,
    memory: vk::DeviceMemory,
    /// The bytes the buffer holds.
    pub(crate) size: u64,
    pool: vk::DescriptorPool,
    set: vk::DescriptorSet,
    commands: vk::CommandPool,
    /// The command buffer of the submission, begun and not yet ended.
    pub(crate) command: vk::CommandBuffer,
    /// A second command buffer of the same pool, for commands that follow a
    /// pause between two submissions. Android uses it where the picture is
    /// changed on the processor between drawing it and presenting it.
    #[cfg_attr(not(target_os = "android"), allow(dead_code))]
    another: vk::CommandBuffer,
}

impl Drop for Storage {
    fn drop(&mut self) {
        // SAFETY: each handle is destroyed once, and a null handle is accepted.
        unsafe {
            self.device.destroy_command_pool(self.commands, None);
            self.device.destroy_descriptor_pool(self.pool, None);
            self.device.destroy_buffer(self.buffer, None);
            self.device.free_memory(self.memory, None);
        }
    }
}

impl Storage {
    /// Writes the input of a frame to the start of the buffer.
    pub(crate) fn write(&self, words: &[u32]) -> Result<()> {
        // SAFETY: the memory is mapped for the size of the buffer, its storage
        // is visible to the processor, and nothing reads it before the commands
        // are submitted.
        unsafe {
            let mapped = self.device
                .map_memory(self.memory, 0, self.size, vk::MemoryMapFlags::empty())
                .map_err(error)?
                .cast::<u32>();
            mapped.copy_from_nonoverlapping(words.as_ptr(), words.len());
            self.device.unmap_memory(self.memory);
        }
        Ok(())
    }

    /// Fills the whole buffer with zero bytes, which is the picture of a screen
    /// with no records.
    #[cfg(target_os = "android")]
    pub(crate) fn clear(&self) {
        // SAFETY: the buffer holds `size` bytes and its command buffer is begun.
        unsafe {
            self.device.cmd_fill_buffer(self.command, self.buffer, 0, self.size, 0);
        }
    }

    /// Reads `out.len()` bytes at `offset` of the buffer, after its commands
    /// have finished.
    pub(crate) fn read(&self, offset: usize, out: &mut [u8]) -> Result<()> {
        // SAFETY: the memory is mapped for the size of the buffer and the
        // commands that wrote it have finished.
        unsafe {
            let mapped = self.device
                .map_memory(self.memory, 0, self.size, vk::MemoryMapFlags::empty())
                .map_err(error)?
                .cast::<u8>();
            out.copy_from_slice(core::slice::from_raw_parts(mapped.add(offset), out.len()));
            self.device.unmap_memory(self.memory);
        }
        Ok(())
    }

    /// Ends the command buffer, submits it to the queue and waits until the
    /// queue has finished. Used where the caller reads the pixels back.
    pub(crate) fn finish(&self, queue: vk::Queue) -> Result<()> {
        self.submit(self.command, queue, vk::Semaphore::null(), vk::Semaphore::null(), vk::Fence::null())?;
        // SAFETY: the queue is one of the device.
        unsafe { self.device.queue_wait_idle(queue).map_err(error) }
    }

    /// Begins the second command buffer of the storage. It is used after the
    /// first was submitted and the queue has finished.
    #[cfg(target_os = "android")]
    pub(crate) fn begin_again(&self) -> Result<vk::CommandBuffer> {
        // SAFETY: the command buffer belongs to a pool of the queue family, and it is begun once.
        unsafe {
            self.device.begin_command_buffer(self.another, &vk::CommandBufferBeginInfo::default()).map_err(error)?;
        }
        Ok(self.another)
    }

    /// Changes `pixels` pixels of the buffer on the processor after its commands
    /// have finished, starting `offset` bytes into the buffer: each gives up the
    /// byte of its red channel to the place of its blue and the other way round,
    /// and its fourth byte is set to 255.
    #[cfg(target_os = "android")]
    pub(crate) fn swap_red_and_blue(&self, offset: usize, pixels: usize) -> Result<()> {
        // SAFETY: the memory is mapped for the size of the buffer, its storage
        // is visible to the processor, and the queue that wrote it is idle.
        unsafe {
            let mapped = self.device
                .map_memory(self.memory, 0, self.size, vk::MemoryMapFlags::empty())
                .map_err(error)?
                .cast::<u8>();
            for pixel in core::slice::from_raw_parts_mut(mapped.add(offset), pixels * 4).chunks_exact_mut(4) {
                pixel.swap(0, 2);
                pixel[3] = 255;
            }
            self.device.unmap_memory(self.memory);
        }
        Ok(())
    }

    /// The device the storage was made on, which outlives it.
    #[cfg(target_os = "android")]
    pub(crate) fn device(&self) -> &ash::Device {
        &self.device
    }

    /// A storage that holds nothing. Releasing it destroys nothing.
    #[cfg(target_os = "android")]
    pub(crate) fn none(device: ash::Device) -> Self {
        Self {
            device,
            buffer: vk::Buffer::null(),
            memory: vk::DeviceMemory::null(),
            size: 0,
            pool: vk::DescriptorPool::null(),
            set: vk::DescriptorSet::null(),
            commands: vk::CommandPool::null(),
            command: vk::CommandBuffer::null(),
            another: vk::CommandBuffer::null(),
        }
    }

    /// Ends a command buffer of the storage and submits it to the queue. When
    /// `wait` is a semaphore, the commands wait for it to be signalled before
    /// they begin. When `signal` is a semaphore, it is signalled when the
    /// commands have finished, and `fence` is signalled then as well.
    pub(crate) fn submit(&self, command: vk::CommandBuffer, queue: vk::Queue, wait: vk::Semaphore, signal: vk::Semaphore, fence: vk::Fence) -> Result<()> {
        // SAFETY: the command buffer is begun and ended once, the queue is one
        // of the device, and a semaphore it names is signalled by the queue.
        unsafe {
            self.device.end_command_buffer(command).map_err(error)?;
            let commands = [command];
            let waits = [wait];
            let stages = [vk::PipelineStageFlags::ALL_COMMANDS];
            let signals = [signal];
            let mut info = vk::SubmitInfo::default().command_buffers(&commands);
            if wait != vk::Semaphore::null() {
                info = info.wait_semaphores(&waits).wait_dst_stage_mask(&stages);
            }
            if signal != vk::Semaphore::null() {
                info = info.signal_semaphores(&signals);
            }
            self.device.queue_submit(queue, &[info], fence).map_err(error)?;
        }
        Ok(())
    }
}

#[cfg(all(test, inuit_gles_test, target_os = "linux", target_arch = "x86_64"))]
#[path = "../tests/gles/parity.rs"]
mod gles;

#[cfg(test)]
mod tests {
    use super::*;
    use inuit_scene::DrawRecord;
    use inuit_text::{MaskPage, RgbaPage};

    #[cfg(target_os = "linux")]
    #[test]
    #[ignore = "set VK_DRIVER_FILES to the Lavapipe ICD only"]
    fn cpu_vulkan_is_explicit_only() {
        let renderer = Renderer::new().unwrap();
        // SAFETY: the renderer owns the instance that selected this device.
        let properties = unsafe { renderer._instance.raw.get_physical_device_properties(renderer.physical) };
        assert_eq!(properties.device_type, vk::PhysicalDeviceType::CPU);
        assert!(Renderer::for_desktop().is_none());
    }

    #[cfg(target_os = "linux")]
    #[test]
    fn desktop_skips_cpu_queues_without_hiding_later_hardware() {
        use vk::{Handle, PhysicalDeviceType as Kind, QueueFlags as Flags};
        let [cpu, graphics, integrated, discrete, virtual_gpu] = [1, 2, 3, 4, 5].map(vk::PhysicalDevice::from_raw);
        let kinds = [Kind::CPU, Kind::DISCRETE_GPU, Kind::INTEGRATED_GPU, Kind::DISCRETE_GPU, Kind::VIRTUAL_GPU];
        let accepts = |p: vk::PhysicalDevice, _| Ok(desktop_device(kinds[p.as_raw() as usize - 1]));
        let families = |p| {
            let mut queues = vec![vk::QueueFamilyProperties::default().queue_flags(Flags::GRAPHICS)];
            if p != graphics {
                queues.push(vk::QueueFamilyProperties::default().queue_flags(Flags::COMPUTE));
            }
            queues
        };
        assert_eq!(compute_queue(vec![cpu, graphics], families, &accepts), None);
        assert_eq!(compute_queue(vec![cpu, graphics, integrated, discrete], families, &accepts), Some((integrated, 1)));
        assert_eq!(compute_queue(vec![discrete, cpu, integrated], families, &accepts), Some((discrete, 1)));
        assert_eq!(compute_queue(vec![cpu, virtual_gpu], families, &accepts), Some((virtual_gpu, 1)));
        assert_eq!(compute_queue(vec![cpu, discrete], families, &|_, _| Ok(true)), Some((cpu, 1)));
    }

    fn blit(page: u32) -> DrawRecord {
        DrawRecord { op: op::BLIT, extra: page, ..DrawRecord::fill([0., 0., 1., 1.], [0., 0., 1., 1.], u32::MAX) }
    }

    #[test]
    fn only_mask_draws_extend_the_directory_before_pictures() {
        let output = Output { width: 1, height: 1, transform: vk::SurfaceTransformFlagsKHR::IDENTITY };
        let masks = [1, 2, 3, 4].each_ref().map(|byte| MaskPage {
            width: 1, height: 1, pixels: std::slice::from_ref(byte),
        });
        let pictures = [RgbaPage { width: 1, height: 1, pixels: &[5, 6, 7, 8] }];
        let image = DrawRecord { op: op::IMAGE, ..blit(0) };
        let rect = DrawRecord { op: op::RECT, ..blit(3) };
        let begin = DrawRecord { op: op::BEGIN, color: 1, ..blit(0) };
        let effect = DrawRecord { op: op::EFFECT, color: 0, ..blit(3) };
        let gradient = DrawRecord::linear_gradient([0., 0., 1., 1.], 0, 1);
        let clip = DrawRecord::rounded_clip([0., 0., 1., 1.], [0.; 4], 0);
        let clipped = DrawRecord { op: op::BLIT | (1 << 8), ..blit(2) };
        for (records, expected, pixels) in [
            (&[rect, image][..], 0, &[][..]),
            (&[begin, effect, image, DrawRecord::end(), gradient][..], 0, &[][..]),
            (&[blit(u32::MAX), image][..], 0, &[][..]),
            (&[blit(0), rect, image][..], 1, &[1][..]),
            (&[clipped, blit(0), image, clip][..], 3, &[1, 3][..]),
            (&[blit(3), image, blit(3), blit(u32::MAX)][..], 4, &[4][..]),
            (&[blit(2), blit(0), blit(1), image][..], 3, &[1, 2, 3][..]),
        ] {
            let source = Source { records, masks: &masks, pictures: &pictures, marks: &[] };
            let table = 7 + records.len() * 16;
            let data = table + 3 * (expected + 1);
            let picture = data + pixels.len();
            let limit = ((picture + 1 + 3 + 1) * 4) as u32;
            let words = pack(&source, output, limit).unwrap().words;
            assert_eq!(words[3] as usize, expected);
            assert_eq!(&words[data..picture], pixels);
            for (page, slot) in words[table..data - 3].chunks_exact(3).enumerate() {
                let value = page as u32 + 1;
                if pixels.contains(&value) {
                    assert_eq!(words[slot[2] as usize], value);
                } else {
                    assert_eq!(slot, &[0, 0, 0]);
                }
            }
            assert_eq!(words[data - 1] as usize, picture);
            assert_eq!(words[picture], 0x05060708);
            assert!(pack(&source, output, limit - 1).is_err());
        }
        let short = MaskPage { width: 2, ..masks[1] };
        let source = Source { records: &[blit(0)], masks: &[masks[0], short], pictures: &[], marks: &[] };
        assert_eq!(pack(&source, output, u32::MAX).err().as_deref(), Some("truncated Vulkan page"));
        let gap = Source { records: &[blit(2)], masks: &[masks[0], short, masks[2]], ..source };
        assert_eq!(pack(&gap, output, u32::MAX).err().as_deref(), Some("truncated Vulkan page"));
    }

    #[test]
    fn retained_pictures_keep_their_slots_but_only_drawn_pixels_take_space() {
        let output = Output { width: 1, height: 1, transform: vk::SurfaceTransformFlagsKHR::IDENTITY };
        let image = |page| DrawRecord { op: op::IMAGE, ..blit(page) };
        let page = RgbaPage { width: 1, height: 1, pixels: &[1, 2, 3, 4] };
        let last = RgbaPage { pixels: &[5, 6, 7, 8], ..page };
        let masks = [MaskPage { width: 1, height: 1, pixels: &[9] }];
        for (records, count, pixels) in [
            (&[blit(0)][..], 0, &[][..]),
            (&[blit(0), image(0), image(u32::MAX)][..], 1, &[0x01020304][..]),
            (&[image(2), blit(0), image(2), image(u32::MAX)][..], 3, &[0x05060708][..]),
            (&[image(2), image(0), blit(0)][..], 3, &[0x01020304, 0x05060708][..]),
        ] {
            let source = Source { records, masks: &masks, pictures: &[page, page, last], marks: &[] };
            let table = 7 + records.len() * 16;
            let data = table + 3 * (1 + count);
            let limit = ((data + 1 + pixels.len() + 3 + 1) * 4) as u32;
            let words = pack(&source, output, limit).unwrap().words;
            assert_eq!(&words[3..5], &[1, count as u32]);
            assert_eq!(words[data], 9);
            assert_eq!(&words[data + 1..words.len() - 3], pixels);
            if count == 3 { assert_eq!(&words[table + 6..table + 9], &[0; 3]); }
            assert!(pack(&source, output, limit - 1).is_err());
        }
        let short = RgbaPage { pixels: &[1, 2, 3], ..page };
        let source = Source { records: &[image(2)], masks: &[], pictures: &[page, short, last], marks: &[] };
        assert_eq!(pack(&source, output, u32::MAX).err().as_deref(), Some("truncated Vulkan page"));
        let tail = Source { records: &[image(0)], ..source };
        assert_eq!(pack(&tail, output, u32::MAX).err().as_deref(), Some("truncated Vulkan page"));
    }

    #[test]
    fn output_steps_address_each_pixel_in_swapchain_order() {
        use vk::SurfaceTransformFlagsKHR as T;
        let source = Source { records: &[], masks: &[], pictures: &[], marks: &[] };
        // The view reads ABC on the first row and DEF on the second.
        for (transform, size, expected) in [
            (T::IDENTITY, (3, 2), b"ABCDEF"),
            (T::ROTATE_90, (2, 3), b"DAEBFC"),
            (T::ROTATE_180, (3, 2), b"FEDCBA"),
            (T::ROTATE_270, (2, 3), b"CFBEAD"),
            (T::HORIZONTAL_MIRROR, (3, 2), b"CBAFED"),
            (T::HORIZONTAL_MIRROR_ROTATE_90, (2, 3), b"FCEBDA"),
            (T::HORIZONTAL_MIRROR_ROTATE_180, (3, 2), b"DEFABC"),
            (T::HORIZONTAL_MIRROR_ROTATE_270, (2, 3), b"ADBECF"),
        ] {
            let output = Output { width: 3, height: 2, transform };
            let extent = output.extent();
            assert_eq!((extent.width, extent.height), size);
            let words = pack(&source, output, 64).unwrap().words;
            assert_eq!(&words[..2], &[3, 2]);
            let at = words[5] as usize;
            let mut image = [0; 6];
            for (i, &pixel) in b"ABCDEF".iter().enumerate() {
                let x = (i % 3) as u32;
                let y = (i / 3) as u32;
                let offset = words[at]
                    .wrapping_add(x.wrapping_mul(words[at + 1]))
                    .wrapping_add(y.wrapping_mul(words[at + 2]));
                image[offset as usize] = pixel;
            }
            assert_eq!(&image, expected, "{transform:?}");
        }
    }

    #[test]
    #[ignore = "requires a Vulkan compute device"]
    fn pre_rotate_on_the_gpu() {
        use inuit_scene::{DrawRecord, op};
        use vk::SurfaceTransformFlagsKHR as T;
        let renderer = Renderer::new().unwrap();
        let pixels: Vec<_> = b"ABCDEF".iter().flat_map(|&red| [red, 0, 0, 255]).collect();
        let source = Source {
            records: &[DrawRecord {
                op: op::IMAGE,
                color: 0,
                rect: [0., 0., 3., 2.],
                clip: [0., 0., 3., 2.],
                detail: [0., 0., 3., 2.],
                extra: 0,
                border: 0.,
            }],
            masks: &[],
            pictures: &[RgbaPage { width: 3, height: 2, pixels: &pixels }],
            marks: &[],
        };
        for (transform, expected) in [(T::ROTATE_90, b"DAEBFC"), (T::ROTATE_180, b"FEDCBA"), (T::ROTATE_270, b"CFBEAD")] {
            let output = Output { width: 3, height: 2, transform };
            let frame = pack(&source, output, renderer.limits.max_storage_buffer_range).unwrap();
            let mut image = [0; 24];
            let storage = renderer.storage(frame.bytes).unwrap();
            storage.write(&frame.words).unwrap();
            renderer.compute(&storage, &frame, 1, 1, (vk::AccessFlags::HOST_READ, vk::PipelineStageFlags::HOST));
            storage.finish(renderer.queue()).unwrap();
            storage.read(frame.words.len() * 4, &mut image).unwrap();
            let red: Vec<_> = image.chunks_exact(4).map(|pixel| pixel[2]).collect();
            assert_eq!(red.as_slice(), expected, "{transform:?}");
        }
    }

    #[test]
    #[ignore = "requires a Vulkan compute device"]
    fn nested_opacity_composites_the_overlap_once_inside_the_group_clip() {
        use inuit_scene::{DrawRecord, op};
        let end = DrawRecord {
            op: op::END,
            color: 0,
            rect: [0.; 4],
            clip: [0.; 4],
            detail: [0.; 4],
            extra: 0,
            border: 0.,
        };
        let view = [0., 0., 2., 1.];
        let rect = DrawRecord { op: op::RECT, color: 0x00ff00ff, rect: view, clip: view, ..end };
        let begin = DrawRecord { op: op::BEGIN, color: 1, border: 0.5, ..rect };
        let source = Source {
            records: &[
                rect,
                DrawRecord { clip: [0., 0., 1., 1.], ..begin },
                begin,
                DrawRecord { color: 0xff0000ff, ..rect },
                DrawRecord { color: 0x0000ff80, ..rect },
                end,
                end,
            ],
            masks: &[],
            pictures: &[],
            marks: &[],
        };
        let picture = Renderer::new().unwrap().render(&source, 2, 1).unwrap();
        // Half-blue over red becomes opaque purple, then quarter-opacity over green.
        assert_eq!(picture.pixels, [32, 191, 32, 255, 0, 255, 0, 255]);
    }

    #[test]
    #[ignore = "requires a Vulkan compute device"]
    fn sibling_blurs_resume_inside_opacity_and_clip_after_filtering() {
        use inuit_scene::DrawRecord;
        let view = [0., 0., 3., 3.];
        let green = DrawRecord::fill(view, view, 0x00ff00ff);
        let outer = DrawRecord { op: op::BEGIN, color: 1, border: 0.5, ..green };
        let blur = DrawRecord { extra: 1, border: 1., ..outer };
        let dot = [1., 1., 1., 1.];
        let end = DrawRecord::end();
        let source = Source {
            records: &[
                green, outer,
                DrawRecord { clip: [0., 0., 1., 3.], ..blur },
                DrawRecord::fill(dot, view, 0xff0000ff), end,
                DrawRecord { clip: [1., 0., 2., 3.], ..blur },
                DrawRecord::fill(dot, view, 0x0000ffff), end, end,
            ],
            masks: &[],
            pictures: &[],
            marks: &[],
        };
        let picture = Renderer::new().unwrap().render(&source, 3, 3).unwrap();
        // A single opaque sample after six rounded steps and before opacity.
        for (i, alpha) in [9u8, 12, 9, 13, 17, 13, 9, 12, 9].into_iter().enumerate() {
            let a = alpha.div_ceil(2);
            let (blue, red) = if i % 3 == 0 { (0, a) } else { (a, 0) };
            assert_eq!(&picture.pixels[i * 4..][..4], &[blue, 255 - a, red, 255]);
        }
    }

    #[test]
    fn pages_leave_room_for_the_last_output_word() {
        let mask = MaskPage {
            width: 5,
            height: 1,
            pixels: &[1, 2, 3, 4, 5],
        };
        let image = RgbaPage {
            width: 1,
            height: 1,
            pixels: &[10, 20, 30, 40],
        };
        let source = Source {
            records: &[blit(0), DrawRecord { op: op::IMAGE, ..blit(0) }],
            masks: &[mask],
            pictures: &[image],
            marks: &[],
        };
        // Seven header words, two draws, two directory entries, three data words, three
        // addressing words and two pixels.
        let output = Output { width: 2, height: 1, transform: vk::SurfaceTransformFlagsKHR::IDENTITY };
        let words = pack(&source, output, 212).unwrap().words;
        assert_eq!(&words[5..7], &[48, 39]);
        assert_eq!(
            &words[39..],
            &[5, 1, 45, 1, 1, 47, 0x04030201, 5, 0x0a141e28, 0, 1, 2]
        );
        assert!(pack(&source, output, 211).is_err());
        assert!(pack(&source, Output { width: u32::MAX, height: u32::MAX, ..output }, u32::MAX).is_err());
        let truncated = Source {
            masks: &[MaskPage { width: 6, ..mask }],
            ..source
        };
        assert!(pack(&truncated, output, 212).is_err());
        let short_image = Source {
            pictures: &[RgbaPage { pixels: &[10, 20, 30], ..image }],
            ..source
        };
        assert!(pack(&short_image, output, 212).is_err());
    }

    #[test]
    fn mask_padding_never_reads_past_the_declared_page() {
        let output = Output { width: 1, height: 1, transform: vk::SurfaceTransformFlagsKHR::IDENTITY };
        let bytes = &[1, 2, 3, 4, 5, 6, 7, 8, 255];
        for (width, last) in [(5, 5), (6, 0x0605), (7, 0x070605), (8, 0x08070605)] {
            let source = Source {
                records: &[blit(0), DrawRecord { op: op::IMAGE, ..blit(0) }],
                masks: &[MaskPage { width, height: 1, pixels: bytes }],
                pictures: &[RgbaPage { width: 1, height: 1, pixels: bytes }],
                marks: &[],
            };
            let frame = pack(&source, output, 208).unwrap();
            assert_eq!(&frame.words[45..], &[0x04030201, last, 0x01020304, 0, 1, 1]);
        }
    }
}
