//! The memory slots are in, and the slots on their way to where a frame may still read.

use std::sync::Arc;

use ash::vk;

use crate::gpu::{Device, Error};
use crate::memory::Buffer;

/// A buffer with rectangles in its first half and their styles in the other.
pub(crate) struct Columns {
    device: Arc<Device>,
    pool: vk::DescriptorPool,
    pub(crate) set: vk::DescriptorSet,
    pub(crate) buffer: Buffer,
}

impl Columns {
    /// `layout` is of a set with both columns, the rectangles first.
    pub(crate) fn new(
        device: &Arc<Device>,
        layout: vk::DescriptorSetLayout,
        bytes: u64,
    ) -> Result<Self, Error> {
        let kind = vk::DescriptorType::STORAGE_BUFFER;
        let column = bytes / 2;
        let usage = vk::BufferUsageFlags::STORAGE_BUFFER | vk::BufferUsageFlags::TRANSFER_DST;
        let mut columns = Self {
            device: Arc::clone(device),
            pool: vk::DescriptorPool::null(),
            set: vk::DescriptorSet::null(),
            buffer: Buffer::new(device, bytes, usage, false)?,
        };
        let sizes = [vk::DescriptorPoolSize::default()
            .ty(kind)
            .descriptor_count(2)];
        let info = vk::DescriptorPoolCreateInfo::default()
            .max_sets(1)
            .pool_sizes(&sizes);
        // SAFETY: `columns` destroys the pool, before the device it holds.
        columns.pool = unsafe { device.handle.create_descriptor_pool(&info, None)? };
        let layouts = [layout];
        let info = vk::DescriptorSetAllocateInfo::default()
            .descriptor_pool(columns.pool)
            .set_layouts(&layouts);
        // SAFETY: the pool has room for one set of this layout.
        columns.set = unsafe { device.handle.allocate_descriptor_sets(&info)?[0] };
        let halves = [0, column].map(|offset| {
            vk::DescriptorBufferInfo::default()
                .buffer(columns.buffer.handle)
                .offset(offset)
                .range(column)
        });
        let writes = [0, 1].map(|binding| {
            vk::WriteDescriptorSet::default()
                .dst_set(columns.set)
                .dst_binding(binding as u32)
                .descriptor_type(kind)
                .buffer_info(&halves[binding..=binding])
        });
        // SAFETY: no frame uses the set yet, and the buffer lives as long as it does.
        unsafe { device.handle.update_descriptor_sets(&writes, &[]) };
        Ok(columns)
    }
}

impl Drop for Columns {
    fn drop(&mut self) {
        // SAFETY: no frame uses the columns by now, for the renderer keeps them until then.
        unsafe { (self.device.handle).destroy_descriptor_pool(self.pool, None) };
    }
}

/// Slots that the next frame copies from one buffer to another.
struct Copy {
    ends: [vk::Buffer; 2],
    region: vk::BufferCopy,
}

/// What the next frame copies to the columns before its pass.
#[derive(Default)]
pub(crate) struct Copies {
    waiting: Vec<Copy>,
    regions: Vec<vk::BufferCopy>,
}

impl Copies {
    pub(crate) fn add(&mut self, from: (vk::Buffer, u64), into: (vk::Buffer, u64), bytes: u64) {
        self.waiting.push(Copy {
            ends: [from.0, into.0],
            region: vk::BufferCopy {
                src_offset: from.1,
                dst_offset: into.1,
                size: bytes,
            },
        });
    }

    /// Copies what is waiting, outside of any pass, after what the frames before read there.
    pub(crate) fn record(&mut self, device: &ash::Device, commands: vk::CommandBuffer) {
        use vk::{AccessFlags as Access, PipelineStageFlags as Stage};

        if self.waiting.is_empty() {
            return;
        }
        let none = vk::DependencyFlags::empty();
        let (reading, copying) = (Stage::VERTEX_SHADER, Stage::TRANSFER);
        let written = [vk::MemoryBarrier::default()
            .src_access_mask(Access::TRANSFER_WRITE)
            .dst_access_mask(Access::SHADER_READ | Access::HOST_WRITE)];
        let next = reading | Stage::HOST;
        // SAFETY: the buffer is recording, and both ends of each copy stay until the frame is
        // done; the regions are inside what was given for them, and apart.
        unsafe {
            device.cmd_pipeline_barrier(commands, reading, copying, none, &[], &[], &[]);
            for copies in self.waiting.chunk_by(|a, b| a.ends == b.ends) {
                let [from, into] = copies[0].ends;
                self.regions.clear();
                self.regions.extend(copies.iter().map(|copy| copy.region));
                device.cmd_copy_buffer(commands, from, into, &self.regions);
            }
            device.cmd_pipeline_barrier(commands, copying, next, none, &written, &[], &[]);
        }
        self.waiting.clear();
    }

    pub(crate) fn clear(&mut self) {
        self.waiting.clear();
    }
}
