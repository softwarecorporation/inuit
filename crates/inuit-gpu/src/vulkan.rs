//! Offscreen Vulkan 1.0 renderer. Each invocation owns one pixel, so records
//! blend in scene order without atomics or a barrier between draws.

use crate::{Picture, Source};
use ash::{Entry, vk};
use std::io::Cursor;

type Result<T> = std::result::Result<T, String>;
const TOO_LARGE: &str = "frame exceeds the Vulkan storage buffer limit";

// Header, unmodified records, page directory (width, height, word offset),
// page contents. The shader writes its result immediately after this input.
fn pack(source: &Source<'_>, width: u32, height: u32, limit: u32) -> Result<Vec<u32>> {
    let count = u64::from(width) * u64::from(height);
    let capacity = u64::from(limit / 4).checked_sub(count).ok_or(TOO_LARGE)? as usize;
    let table = 6 + source.records.len() * 16;
    let data = table + (source.masks.len() + source.pictures.len()) * 3;
    if data > capacity {
        return Err(TOO_LARGE.into());
    }
    let mut words = vec![
        width,
        height,
        table as u32,
        source.masks.len() as u32,
        source.pictures.len() as u32,
        0,
    ];
    // DrawRecord is repr(C), 16 initialized 32-bit fields with no padding.
    let records =
        unsafe { std::slice::from_raw_parts(source.records.as_ptr().cast::<u32>(), table - 6) };
    words.extend_from_slice(records);
    words.resize(data, 0);
    let masks = source
        .masks
        .iter()
        .map(|p| (p.width, p.height, p.pixels, true));
    let pictures = source
        .pictures
        .iter()
        .map(|p| (p.width, p.height, p.pixels, false));
    for (i, (w, h, bytes, mask)) in masks.chain(pictures).enumerate() {
        let pixels = u64::from(w) * u64::from(h);
        let len = if mask { pixels.div_ceil(4) } else { pixels };
        if len > (capacity - words.len()) as u64 {
            return Err(TOO_LARGE.into());
        }
        let n = pixels as usize * if mask { 1 } else { 4 };
        let bytes = bytes.get(..n).ok_or("truncated Vulkan page")?;
        let at = table + i * 3;
        let base = words.len() as u32;
        words[at..at + 3].copy_from_slice(&[w, h, base]);
        for chunk in bytes.chunks(4) {
            let mut b = [0; 4];
            b[..chunk.len()].copy_from_slice(chunk);
            words.push(if mask {
                u32::from_le_bytes(b)
            } else {
                u32::from_be_bytes(b)
            });
        }
    }
    words[5] = words.len() as u32;
    Ok(words)
}

struct Instance {
    _entry: Entry,
    raw: ash::Instance,
}

impl Drop for Instance {
    fn drop(&mut self) {
        unsafe { self.raw.destroy_instance(None) }
    }
}

/// Owns one compute queue and its pipeline. Rendering waits for readback.
pub struct Renderer {
    _instance: Instance,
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

impl Renderer {
    /// Load the system driver at run time so software drawing needs no loader.
    pub fn new() -> Result<Self> {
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
            let mut extensions = Vec::new();
            for name in [portability, properties] {
                if available
                    .iter()
                    .any(|e| e.extension_name_as_c_str() == Ok(name))
                {
                    extensions.push(name.as_ptr());
                }
            }
            if extensions.contains(&portability.as_ptr()) {
                info = info.flags(vk::InstanceCreateFlags::ENUMERATE_PORTABILITY_KHR);
            }
            info = info.enabled_extension_names(&extensions);
            let raw = entry.create_instance(&info, None).map_err(error)?;
            let instance = Instance { _entry: entry, raw };
            let api = &instance.raw;
            let (physical, family) = api
                .enumerate_physical_devices()
                .map_err(error)?
                .into_iter()
                .find_map(|p| {
                    api.get_physical_device_queue_family_properties(p)
                        .iter()
                        .position(|q| q.queue_flags.contains(vk::QueueFlags::COMPUTE))
                        .map(|i| (p, i as u32))
                })
                .ok_or("no Vulkan compute queue")?;
            let queues = [vk::DeviceQueueCreateInfo::default()
                .queue_family_index(family)
                .queue_priorities(&[1.0])];
            let mut info = vk::DeviceCreateInfo::default().queue_create_infos(&queues);
            let subset = ash::khr::portability_subset::NAME;
            let names = [subset.as_ptr()];
            if api
                .enumerate_device_extension_properties(physical)
                .map_err(error)?
                .iter()
                .any(|e| e.extension_name_as_c_str() == Ok(subset))
            {
                info = info.enabled_extension_names(&names);
            }
            let mut renderer = Self {
                device: api.create_device(physical, &info, None).map_err(error)?,
                limits: api.get_physical_device_properties(physical).limits,
                memory: api.get_physical_device_memory_properties(physical),
                _instance: instance,
                family,
                set: vk::DescriptorSetLayout::null(),
                layout: vk::PipelineLayout::null(),
                pipeline: vk::Pipeline::null(),
            };
            renderer.create_pipeline().map_err(error)?;
            Ok(renderer)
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
        let words = pack(source, width, height, self.limits.max_storage_buffer_range)?;
        let mut pixels = vec![0; width as usize * height as usize * 4];
        if !pixels.is_empty() && !source.records.is_empty() {
            self.dispatch(&words, &mut pixels, x, y).map_err(error)?;
        }
        Ok(Picture {
            width,
            height,
            pixels,
        })
    }

    fn dispatch(
        &self,
        words: &[u32],
        pixels: &mut [u8],
        x: u32,
        y: u32,
    ) -> std::result::Result<(), vk::Result> {
        let d = &self.device;
        let size = (std::mem::size_of_val(words) + pixels.len()) as u64;
        let info = vk::BufferCreateInfo::default()
            .size(size)
            .usage(vk::BufferUsageFlags::STORAGE_BUFFER);
        // Every resource belongs to this submission. Drop releases even a
        // partially allocated frame; no work is in flight after queue_wait_idle.
        unsafe {
            let mut frame = Frame {
                device: d,
                buffer: d.create_buffer(&info, None)?,
                memory: vk::DeviceMemory::null(),
                pool: vk::DescriptorPool::null(),
                commands: vk::CommandPool::null(),
            };
            let req = d.get_buffer_memory_requirements(frame.buffer);
            let flags =
                vk::MemoryPropertyFlags::HOST_VISIBLE | vk::MemoryPropertyFlags::HOST_COHERENT;
            let index = self
                .memory
                .memory_types_as_slice()
                .iter()
                .enumerate()
                .find(|(i, ty)| {
                    req.memory_type_bits & (1 << i) != 0 && ty.property_flags.contains(flags)
                })
                .ok_or(vk::Result::ERROR_FEATURE_NOT_PRESENT)?
                .0;
            let alloc = vk::MemoryAllocateInfo::default()
                .allocation_size(req.size)
                .memory_type_index(index as u32);
            frame.memory = d.allocate_memory(&alloc, None)?;
            d.bind_buffer_memory(frame.buffer, frame.memory, 0)?;
            let mapped = d
                .map_memory(frame.memory, 0, size, vk::MemoryMapFlags::empty())?
                .cast::<u32>();
            mapped.copy_from_nonoverlapping(words.as_ptr(), words.len());

            let storage = vk::DescriptorType::STORAGE_BUFFER;
            let sizes = [vk::DescriptorPoolSize {
                ty: storage,
                descriptor_count: 1,
            }];
            frame.pool = d.create_descriptor_pool(
                &vk::DescriptorPoolCreateInfo::default()
                    .pool_sizes(&sizes)
                    .max_sets(1),
                None,
            )?;
            let set = d.allocate_descriptor_sets(
                &vk::DescriptorSetAllocateInfo::default()
                    .descriptor_pool(frame.pool)
                    .set_layouts(&[self.set]),
            )?[0];
            let buffers = [vk::DescriptorBufferInfo::default()
                .buffer(frame.buffer)
                .range(size)];
            d.update_descriptor_sets(
                &[vk::WriteDescriptorSet::default()
                    .dst_set(set)
                    .descriptor_type(storage)
                    .buffer_info(&buffers)],
                &[],
            );

            frame.commands = d.create_command_pool(
                &vk::CommandPoolCreateInfo::default().queue_family_index(self.family),
                None,
            )?;
            let cmd = d.allocate_command_buffers(
                &vk::CommandBufferAllocateInfo::default()
                    .command_pool(frame.commands)
                    .command_buffer_count(1),
            )?[0];
            d.begin_command_buffer(cmd, &vk::CommandBufferBeginInfo::default())?;
            d.cmd_bind_pipeline(cmd, vk::PipelineBindPoint::COMPUTE, self.pipeline);
            d.cmd_bind_descriptor_sets(
                cmd,
                vk::PipelineBindPoint::COMPUTE,
                self.layout,
                0,
                &[set],
                &[],
            );
            d.cmd_dispatch(cmd, x, y, 1);
            let barrier = vk::MemoryBarrier::default()
                .src_access_mask(vk::AccessFlags::SHADER_WRITE)
                .dst_access_mask(vk::AccessFlags::HOST_READ);
            d.cmd_pipeline_barrier(
                cmd,
                vk::PipelineStageFlags::COMPUTE_SHADER,
                vk::PipelineStageFlags::HOST,
                vk::DependencyFlags::empty(),
                &[barrier],
                &[],
                &[],
            );
            d.end_command_buffer(cmd)?;
            let queue = d.get_device_queue(self.family, 0);
            d.queue_submit(
                queue,
                &[vk::SubmitInfo::default().command_buffers(&[cmd])],
                vk::Fence::null(),
            )?;
            d.queue_wait_idle(queue)?;
            pixels
                .as_mut_ptr()
                .copy_from_nonoverlapping(mapped.add(words.len()).cast(), pixels.len());
            d.unmap_memory(frame.memory);
        }
        Ok(())
    }
}

struct Frame<'a> {
    device: &'a ash::Device,
    buffer: vk::Buffer,
    memory: vk::DeviceMemory,
    pool: vk::DescriptorPool,
    commands: vk::CommandPool,
}

impl Drop for Frame<'_> {
    fn drop(&mut self) {
        unsafe {
            self.device.destroy_command_pool(self.commands, None);
            self.device.destroy_descriptor_pool(self.pool, None);
            self.device.destroy_buffer(self.buffer, None);
            self.device.free_memory(self.memory, None);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use inuit_text::{MaskPage, RgbaPage};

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
            records: &[],
            masks: &[mask],
            pictures: &[image],
            marks: &[],
        };
        // Six header words, two directory entries, three data words, two pixels.
        let words = pack(&source, 2, 1, 68).unwrap();
        assert_eq!(
            &words[5..],
            &[15, 5, 1, 12, 1, 1, 14, 0x04030201, 5, 0x0a141e28]
        );
        assert!(pack(&source, 2, 1, 67).is_err());
        assert!(pack(&source, u32::MAX, u32::MAX, u32::MAX).is_err());
        let truncated = Source {
            masks: &[MaskPage { width: 6, ..mask }],
            ..source
        };
        assert!(pack(&truncated, 2, 1, 68).is_err());
    }
}
