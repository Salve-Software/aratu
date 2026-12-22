//! The glyph atlas and the images on the GPU, and the texels on their way there.

use std::sync::Arc;

use aratu_render::{Allocation, BlockAllocator};
use aratu_scene::AtlasRegion;
use ash::vk;

use crate::gpu::{Device, Error};
use crate::memory::{Image, ImageHeap, WHOLE};

/// Images that can be bound with what one pool holds.
const SETS: u64 = 64;

/// Descriptor sets with an image each, all made at once and given out one by one.
struct Sets {
    device: Arc<Device>,
    pool: vk::DescriptorPool,
    sets: Vec<vk::DescriptorSet>,
}

impl Sets {
    fn new(device: &Arc<Device>, layout: vk::DescriptorSetLayout) -> Result<Self, Error> {
        let sizes = [
            vk::DescriptorType::SAMPLED_IMAGE,
            vk::DescriptorType::SAMPLER,
        ]
        .map(|kind| {
            vk::DescriptorPoolSize::default()
                .ty(kind)
                .descriptor_count(SETS as u32)
        });
        let info = vk::DescriptorPoolCreateInfo::default()
            .max_sets(SETS as u32)
            .pool_sizes(&sizes);
        // SAFETY: the pool goes before the device, which it holds.
        let pool = unsafe { device.handle.create_descriptor_pool(&info, None)? };
        let mut made = Self {
            device: Arc::clone(device),
            pool,
            sets: Vec::new(),
        };
        let layouts = [layout; SETS as usize];
        let info = vk::DescriptorSetAllocateInfo::default()
            .descriptor_pool(pool)
            .set_layouts(&layouts);
        // SAFETY: the pool has room for this many sets of this layout.
        made.sets = unsafe { device.handle.allocate_descriptor_sets(&info)? };
        Ok(made)
    }
}

impl Drop for Sets {
    fn drop(&mut self) {
        // SAFETY: a texture holds its set until no frame uses it, and the pool takes them along.
        unsafe { (self.device.handle).destroy_descriptor_pool(self.pool, None) };
    }
}

/// An image that shaders sample, and whether texels were sent to it.
pub(crate) struct Texture {
    image: Image,
    set: Allocation<Sets>,
    size: [u32; 2],
    filled: bool,
}

impl Texture {
    pub(crate) fn set(&self) -> vk::DescriptorSet {
        self.set.sets[self.set.start() as usize]
    }
}

/// Texels to be copied to all or part of an image, maybe its first, as the next frame starts.
struct Fill {
    from: (vk::Buffer, u64),
    into: vk::Image,
    first: bool,
    whole: bool,
    region: AtlasRegion,
}

/// Where textures are made, and the texels that the next frame copies to them.
pub(crate) struct Textures {
    device: Arc<Device>,
    layout: vk::DescriptorSetLayout,
    heap: ImageHeap,
    sets: BlockAllocator<Sets>,
    waiting: Vec<Fill>,
    barriers: Vec<vk::ImageMemoryBarrier<'static>>,
}

impl Textures {
    /// `layout` is of a set with an image and a sampler, and outlives this.
    pub(crate) fn new(device: &Arc<Device>, layout: vk::DescriptorSetLayout) -> Self {
        Self {
            device: Arc::clone(device),
            layout,
            heap: ImageHeap::new(),
            sets: BlockAllocator::with_spare(SETS),
            waiting: Vec::new(),
            barriers: Vec::new(),
        }
    }

    pub(crate) fn make(&mut self, size: [u32; 2], format: vk::Format) -> Result<Texture, Error> {
        let usage = vk::ImageUsageFlags::SAMPLED | vk::ImageUsageFlags::TRANSFER_DST;
        let image = Image::new(&self.device, &mut self.heap, size, format, usage)?;
        let (device, layout) = (&self.device, self.layout);
        let more = |_| Ok::<_, Error>((Sets::new(device, layout)?, SETS));
        let set = self.sets.allocate(1, 1, |_| true, more)?;
        let texture = Texture {
            image,
            set,
            size,
            filled: false,
        };
        let infos = [vk::DescriptorImageInfo::default()
            .image_view(texture.image.view)
            .image_layout(vk::ImageLayout::SHADER_READ_ONLY_OPTIMAL)];
        let write = vk::WriteDescriptorSet::default()
            .dst_set(texture.set())
            .dst_binding(0)
            .descriptor_type(vk::DescriptorType::SAMPLED_IMAGE)
            .image_info(&infos);
        // SAFETY: the set belongs to this texture alone, and no frame uses it yet.
        unsafe { device.handle.update_descriptor_sets(&[write], &[]) };
        Ok(texture)
    }

    /// Has the next frame copy rows of texels from a buffer to a part of a texture.
    pub(crate) fn fill(
        &mut self,
        texture: &mut Texture,
        region: AtlasRegion,
        from: (vk::Buffer, u64),
    ) {
        self.waiting.push(Fill {
            from,
            into: texture.image.handle,
            first: !std::mem::replace(&mut texture.filled, true),
            whole: [region.width, region.height] == texture.size,
            region,
        });
    }

    /// Copies what is waiting, outside of any pass, and leaves it ready to be sampled.
    pub(crate) fn record(&mut self, commands: vk::CommandBuffer) {
        use vk::PipelineStageFlags as Stage;

        if self.waiting.is_empty() {
            return;
        }
        let handle = &self.device.handle;
        let none = vk::DependencyFlags::empty();
        self.barriers.clear();
        for copy in &self.waiting {
            if self.barriers.iter().any(|made| made.image == copy.into) {
                continue;
            }
            let before = match copy.first {
                true => vk::ImageLayout::UNDEFINED,
                false => vk::ImageLayout::SHADER_READ_ONLY_OPTIMAL,
            };
            let barrier = vk::ImageMemoryBarrier::default()
                .image(copy.into)
                .subresource_range(WHOLE)
                .old_layout(before)
                .new_layout(vk::ImageLayout::TRANSFER_DST_OPTIMAL)
                .dst_access_mask(vk::AccessFlags::TRANSFER_WRITE)
                .src_queue_family_index(vk::QUEUE_FAMILY_IGNORED)
                .dst_queue_family_index(vk::QUEUE_FAMILY_IGNORED);
            self.barriers.push(barrier);
        }
        let (sampling, copying) = (Stage::FRAGMENT_SHADER, Stage::TRANSFER);
        // SAFETY: the buffer is recording, and the images stay until the frame is done.
        unsafe {
            handle.cmd_pipeline_barrier(commands, sampling, copying, none, &[], &[], &self.barriers)
        };
        let layout = vk::ImageLayout::TRANSFER_DST_OPTIMAL;
        for (at, copy) in self.waiting.iter().enumerate() {
            let clears = copy.first && !copy.whole;
            if clears {
                let nothing = vk::ClearColorValue::default();
                // SAFETY: the buffer is recording, and the barriers left the image in this layout.
                unsafe {
                    handle.cmd_clear_color_image(commands, copy.into, layout, &nothing, &[WHOLE])
                };
            }
            let earlier = &self.waiting[..at];
            if clears || earlier.iter().any(|earlier| earlier.into == copy.into) {
                let again = [vk::MemoryBarrier::default()
                    .src_access_mask(vk::AccessFlags::TRANSFER_WRITE)
                    .dst_access_mask(vk::AccessFlags::TRANSFER_WRITE)];
                // SAFETY: the buffer is recording.
                unsafe {
                    handle.cmd_pipeline_barrier(commands, copying, copying, none, &again, &[], &[])
                };
            }
            let AtlasRegion {
                x,
                y,
                width,
                height,
            } = copy.region;
            let (from, start) = copy.from;
            let region = vk::BufferImageCopy::default()
                .buffer_offset(start)
                .image_subresource(vk::ImageSubresourceLayers {
                    aspect_mask: vk::ImageAspectFlags::COLOR,
                    mip_level: 0,
                    base_array_layer: 0,
                    layer_count: 1,
                })
                .image_offset(vk::Offset3D {
                    x: x as i32,
                    y: y as i32,
                    z: 0,
                })
                .image_extent(vk::Extent3D {
                    width,
                    height,
                    depth: 1,
                });
            // SAFETY: the rows are packed in the buffer and the region is inside the image, which
            // the barriers above left in this layout.
            unsafe {
                handle.cmd_copy_buffer_to_image(commands, from, copy.into, layout, &[region])
            };
        }
        for barrier in &mut self.barriers {
            barrier.old_layout = vk::ImageLayout::TRANSFER_DST_OPTIMAL;
            barrier.new_layout = vk::ImageLayout::SHADER_READ_ONLY_OPTIMAL;
            barrier.src_access_mask = vk::AccessFlags::TRANSFER_WRITE;
            barrier.dst_access_mask = vk::AccessFlags::SHADER_READ;
        }
        // SAFETY: as for the barriers before the copies.
        unsafe {
            handle.cmd_pipeline_barrier(commands, copying, sampling, none, &[], &[], &self.barriers)
        };
        self.waiting.clear();
    }

    /// Gives back the memory that no texture is in.
    pub(crate) fn trim(&mut self) {
        self.sets.trim();
        self.heap.trim();
    }

    /// Lets go of the memory of textures that are gone, and of what was on its way to them.
    pub(crate) fn release(&mut self) {
        self.waiting.clear();
        self.sets.free_empty();
        self.heap.release();
    }
}
