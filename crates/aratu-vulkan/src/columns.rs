//! The slots of every layer, in two columns that they all share.

use std::ops::Range;
use std::sync::Arc;

use aratu_render::StoreChange;
use aratu_scene::Rect;
use ash::vk;
use bytemuck::Pod;

use crate::blocks::{Blocks, Part};
use crate::frames::{Frames, Retired};
use crate::gpu::{Device, Error};
use crate::memory::{Buffer, Staging};

/// Slots of the first block; each one after it is twice as long, up to the longest.
const FIRST_BLOCK: u64 = 2_048;
const LONGEST_BLOCK: u64 = 32_768;
/// The multiple of slots a store starts at.
const ALIGN: u64 = 16;
/// Bytes of a slot in either column.
const SLOT: usize = size_of::<Rect>();

/// A buffer with the rectangles of a run of slots and, after them all, their styles.
pub(crate) struct Columns {
    device: Arc<Device>,
    pool: vk::DescriptorPool,
    set: vk::DescriptorSet,
    buffer: Buffer,
    length: usize,
}

impl Columns {
    /// `layout` is of a set with both columns, the rectangles first.
    fn new(
        device: &Arc<Device>,
        layout: vk::DescriptorSetLayout,
        length: u64,
    ) -> Result<Self, Error> {
        let kind = vk::DescriptorType::STORAGE_BUFFER;
        let column = length * SLOT as u64;
        let usage = vk::BufferUsageFlags::STORAGE_BUFFER | vk::BufferUsageFlags::TRANSFER_DST;
        let mut columns = Self {
            device: Arc::clone(device),
            pool: vk::DescriptorPool::null(),
            set: vk::DescriptorSet::null(),
            buffer: Buffer::new(device, 2 * column, usage, false)?,
            length: length as usize,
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

    /// Where the column of styles starts, in bytes.
    fn styles(&self) -> usize {
        self.length * SLOT
    }
}

impl Drop for Columns {
    fn drop(&mut self) {
        // SAFETY: no frame uses the columns by now, for `Frames` keeps them until then.
        unsafe { (self.device.handle).destroy_descriptor_pool(self.pool, None) };
    }
}

/// Where a store is in the columns, and the last frame that was drawn from there.
pub(crate) struct Span {
    part: Part<Columns>,
    pub(crate) slots: u32,
    pub(crate) used: u64,
}

impl Span {
    /// What binds the columns it is in.
    pub(crate) fn set(&self) -> vk::DescriptorSet {
        self.part.set
    }

    pub(crate) fn first(&self) -> u32 {
        self.part.start() as u32
    }

    fn retire(self, frames: &mut Frames) {
        frames.retire(self.used, Retired::Columns(self.part));
    }

    /// The bytes that changed, and where in the buffer they go.
    fn writes<'a, S: Pod>(
        &self,
        change: &StoreChange<'a, S>,
    ) -> impl Iterator<Item = (usize, &'a [u8])> + use<'a, S> {
        const { assert!(size_of::<S>() == SLOT, "both columns have the same slots") };
        let (first, styles) = (self.part.start() as usize, self.part.styles());
        change.runs().flat_map(move |told| {
            let at = (first + told.run.slots.start) * SLOT;
            let rects: &[u8] = bytemuck::cast_slice(told.rects);
            let looks: &[u8] = bytemuck::cast_slice(told.styles);
            let columns = [
                (told.run.rects, at, rects),
                (told.run.styles, styles + at, looks),
            ];
            (columns.into_iter()).filter_map(|(changed, at, bytes)| changed.then_some((at, bytes)))
        })
    }
}

/// Slots on their way to where a frame may still read, to get there once it is through with them.
struct Copy {
    from: Part<Buffer>,
    into: vk::Buffer,
    regions: Range<usize>,
}

/// Finds room in the columns for each store, and brings what changed to it.
pub(crate) struct ColumnHeap {
    device: Arc<Device>,
    layout: vk::DescriptorSetLayout,
    blocks: Blocks<Columns>,
    waiting: Vec<Copy>,
    regions: Vec<vk::BufferCopy>,
}

impl ColumnHeap {
    /// `layout` is of a set with both columns, and outlives this.
    pub(crate) fn new(device: &Arc<Device>, layout: vk::DescriptorSetLayout) -> Self {
        Self {
            device: Arc::clone(device),
            layout,
            blocks: Blocks::sparing(u64::MAX),
            waiting: Vec::new(),
            regions: Vec::new(),
        }
    }

    fn part(&mut self, slots: u64) -> Result<Part<Columns>, Error> {
        self.blocks.part(
            slots,
            ALIGN,
            |_| true,
            |count| {
                let usual = (FIRST_BLOCK << count.min(16)).min(LONGEST_BLOCK);
                let length = usual.max(slots);
                Ok((Columns::new(&self.device, self.layout, length)?, length))
            },
        )
    }

    /// Writes what changed in place, or has it copied there by the next frame if the last reads it.
    pub(crate) fn take<S: Pod>(
        &mut self,
        span: &mut Option<Span>,
        change: &StoreChange<'_, S>,
        frames: &mut Frames,
        staging: &mut Staging,
    ) -> Result<(), Error> {
        if change.slots == 0 {
            if let Some(gone) = span.take() {
                gone.retire(frames);
            }
            return Ok(());
        }
        if let Some(room) = change.room {
            let fresh = Span {
                part: self.part(u64::from(room))?,
                slots: 0,
                used: 0,
            };
            if let Some(old) = span.replace(fresh) {
                old.retire(frames);
            }
        }
        let Some(span) = span else { return Ok(()) };
        let fits = u64::from(change.slots) <= span.part.length();
        assert!(fits, "a store outgrew its room and nobody told");
        span.slots = change.slots;
        if !frames.uses(span.used) {
            for (at, bytes) in span.writes(change) {
                span.part.buffer.write(at, bytes);
            }
            return Ok(());
        }
        let bytes = span.writes(change).map(|(_, bytes)| bytes.len() as u64);
        let bytes = bytes.sum();
        if bytes == 0 {
            return Ok(());
        }
        let from = staging.part(bytes)?;
        let (mut next, first) = (from.start(), self.regions.len());
        for (at, bytes) in span.writes(change) {
            from.write(next as usize, bytes);
            let region = vk::BufferCopy {
                src_offset: next,
                dst_offset: at as u64,
                size: bytes.len() as u64,
            };
            self.regions.push(region);
            next += region.size;
        }
        self.waiting.push(Copy {
            from,
            into: span.part.buffer.handle,
            regions: first..self.regions.len(),
        });
        span.used = frames.next();
        Ok(())
    }

    /// Copies what is waiting, outside of any pass, after what the frames before read there.
    pub(crate) fn record(&mut self, commands: vk::CommandBuffer, frames: &mut Frames) {
        use vk::{AccessFlags as Access, PipelineStageFlags as Stage};

        if self.waiting.is_empty() {
            return;
        }
        let device = &self.device.handle;
        let none = vk::DependencyFlags::empty();
        let (reading, copying) = (Stage::VERTEX_SHADER, Stage::TRANSFER);
        let written = [vk::MemoryBarrier::default()
            .src_access_mask(Access::TRANSFER_WRITE)
            .dst_access_mask(Access::SHADER_READ | Access::HOST_WRITE)];
        let next = reading | Stage::HOST;
        // SAFETY: the buffer is recording, and `Frames` keeps both ends of each copy until the
        // frame is done; the regions of one are inside its part and its span, and apart.
        unsafe {
            device.cmd_pipeline_barrier(commands, reading, copying, none, &[], &[], &[]);
            for copy in &self.waiting {
                let regions = &self.regions[copy.regions.clone()];
                device.cmd_copy_buffer(commands, copy.from.handle, copy.into, regions);
            }
            device.cmd_pipeline_barrier(commands, copying, next, none, &written, &[], &[]);
        }
        let now = frames.next();
        for copy in self.waiting.drain(..) {
            frames.retire(now, Retired::Staging(copy.from));
        }
        self.regions.clear();
    }

    #[cfg(test)]
    pub(crate) fn blocks(&self) -> usize {
        self.blocks.len()
    }

    /// Gives back the memory that no store is in, but for one block.
    pub(crate) fn trim(&mut self) {
        self.blocks.trim();
    }

    pub(crate) fn release(&mut self) {
        self.waiting.clear();
        self.regions.clear();
        self.blocks.release();
    }

    /// Bytes of both columns of every block, in use or not.
    pub(crate) fn bytes(&self) -> u64 {
        self.blocks.units() * 2 * SLOT as u64
    }
}
