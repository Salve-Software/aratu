//! The slots of every layer, in two columns that they all share.

use std::sync::Arc;

use aratu_render::SyncStats;
use aratu_scene::{Rect, Store};
use ash::vk;
use bytemuck::Pod;

use crate::blocks::{Blocks, Part};
use crate::frames::{Frames, Retired};
use crate::gpu::{Device, Error};
use crate::memory::Buffer;

/// Slots of the first block; each one after it is twice as long, up to the longest.
const FIRST_BLOCK: u64 = 2_048;
const LONGEST_BLOCK: u64 = 32_768;
/// Slots a store takes at least, and the multiple of them it starts at.
const MIN_SLOTS: u64 = 16;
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
        let usage = vk::BufferUsageFlags::STORAGE_BUFFER;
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
}

/// Finds room in the columns for each store, and brings what changed to it.
pub(crate) struct ColumnHeap {
    device: Arc<Device>,
    layout: vk::DescriptorSetLayout,
    blocks: Blocks<Columns>,
}

impl ColumnHeap {
    /// `layout` is of a set with both columns, and outlives this.
    pub(crate) fn new(device: &Arc<Device>, layout: vk::DescriptorSetLayout) -> Self {
        Self {
            device: Arc::clone(device),
            layout,
            blocks: Blocks::sparing(u64::MAX),
        }
    }

    fn part(&mut self, slots: u64) -> Result<Part<Columns>, Error> {
        let capacity = slots.next_power_of_two().max(MIN_SLOTS);
        self.blocks.part(
            capacity,
            MIN_SLOTS,
            |_| true,
            |count| {
                let usual = (FIRST_BLOCK << count.min(16)).min(LONGEST_BLOCK);
                let length = usual.max(capacity);
                Ok((Columns::new(&self.device, self.layout, length)?, length))
            },
        )
    }

    /// Writes the pages that changed in place, or all of the store elsewhere if a frame reads them.
    pub(crate) fn sync<S: Pod + Default + PartialEq>(
        &mut self,
        span: &mut Option<Span>,
        store: &mut Store<S>,
        frames: &mut Frames,
        stats: &mut SyncStats,
    ) -> Result<(), Error> {
        const { assert!(size_of::<S>() == SLOT, "both columns have the same slots") };
        let slots = store.slots() as u64;
        if slots == 0 {
            if let Some(gone) = span.take() {
                gone.retire(frames);
            }
            return Ok(());
        }
        if span.is_some() && !store.is_dirty() {
            return Ok(());
        }
        let stays = |span: &Span| slots <= span.part.length() && !frames.uses(span.used);
        if !span.as_ref().is_some_and(stays) {
            let part = self.part(slots)?;
            let fresh = Span {
                part,
                slots: 0,
                used: 0,
            };
            if let Some(old) = span.replace(fresh) {
                old.retire(frames);
            }
            store.invalidate();
        }
        let Some(span) = span else { return Ok(()) };
        span.slots = slots as u32;
        let (columns, first) = (&*span.part, span.part.start() as usize);
        store.flush_rects(|at, rects| {
            let bytes: &[u8] = bytemuck::cast_slice(rects);
            columns.buffer.write((first + at) * SLOT, bytes);
            stats.add(bytes.len() as u64);
        });
        store.flush_styles(|at, styles| {
            let bytes: &[u8] = bytemuck::cast_slice(styles);
            let offset = columns.styles() + (first + at) * SLOT;
            columns.buffer.write(offset, bytes);
            stats.add(bytes.len() as u64);
        });
        Ok(())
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
        self.blocks.release();
    }

    /// Bytes of both columns of every block, in use or not.
    pub(crate) fn bytes(&self) -> u64 {
        self.blocks.units() * 2 * SLOT as u64
    }
}
