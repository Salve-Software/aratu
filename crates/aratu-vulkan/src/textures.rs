use std::sync::Arc;

use aratu_render::{Allocation, BlockAllocator};
use aratu_scene::TexelRegion;
use ash::vk;

use crate::gpu::{Device, Error};
use crate::memory::{Image, ImageHeap, WHOLE_IMAGE};
use crate::pipelines::RenderPass;
use crate::surface::Framebuffer;

const SETS_PER_POOL: u64 = 64;
const COPY_LAYOUT: vk::ImageLayout = vk::ImageLayout::TRANSFER_DST_OPTIMAL;
const COPYING: vk::PipelineStageFlags = vk::PipelineStageFlags::TRANSFER;
const SAMPLING: vk::PipelineStageFlags = vk::PipelineStageFlags::FRAGMENT_SHADER;
const DRAWING: vk::PipelineStageFlags = vk::PipelineStageFlags::COLOR_ATTACHMENT_OUTPUT;

struct DescriptorSets {
    device: Arc<Device>,
    pool: vk::DescriptorPool,
    sets: Vec<vk::DescriptorSet>,
}

impl DescriptorSets {
    fn new(device: &Arc<Device>, layout: vk::DescriptorSetLayout) -> Result<Self, Error> {
        let sizes = [
            vk::DescriptorType::SAMPLED_IMAGE,
            vk::DescriptorType::SAMPLER,
        ]
        .map(|kind| {
            vk::DescriptorPoolSize::default()
                .ty(kind)
                .descriptor_count(SETS_PER_POOL as u32)
        });
        let info = vk::DescriptorPoolCreateInfo::default()
            .max_sets(SETS_PER_POOL as u32)
            .pool_sizes(&sizes);
        // SAFETY: the pool goes before the device, which it holds.
        let pool = unsafe { device.handle.create_descriptor_pool(&info, None)? };
        let mut made = Self {
            device: Arc::clone(device),
            pool,
            sets: Vec::new(),
        };
        let layouts = [layout; SETS_PER_POOL as usize];
        let info = vk::DescriptorSetAllocateInfo::default()
            .descriptor_pool(pool)
            .set_layouts(&layouts);
        // SAFETY: the pool has room for this many sets of this layout.
        made.sets = unsafe { device.handle.allocate_descriptor_sets(&info)? };
        Ok(made)
    }
}

impl Drop for DescriptorSets {
    fn drop(&mut self) {
        // SAFETY: a texture holds its set until no frame uses it, and the pool takes them along.
        unsafe { (self.device.handle).destroy_descriptor_pool(self.pool, None) };
    }
}

pub(crate) struct Texture {
    framebuffer: Option<Framebuffer>,
    image: Image,
    set: Allocation<DescriptorSets>,
    pub(crate) size: [u32; 2],
    filled: bool,
}

impl Texture {
    pub(crate) fn set(&self) -> vk::DescriptorSet {
        self.set.sets[self.set.start() as usize]
    }

    pub(crate) fn framebuffer(&self) -> vk::Framebuffer {
        let framebuffer = self.framebuffer.as_ref();
        framebuffer.map_or(vk::Framebuffer::null(), |made| made.handle)
    }
}

struct PendingUpload {
    from: (vk::Buffer, u64),
    into: vk::Image,
    first: bool,
    whole: bool,
    region: TexelRegion,
}

pub(crate) struct Textures {
    device: Arc<Device>,
    layout: vk::DescriptorSetLayout,
    heap: ImageHeap,
    sets: BlockAllocator<DescriptorSets>,
    waiting: Vec<PendingUpload>,
    barriers: Vec<vk::ImageMemoryBarrier<'static>>,
}

impl Textures {
    pub(crate) fn new(device: &Arc<Device>, layout: vk::DescriptorSetLayout) -> Self {
        Self {
            device: Arc::clone(device),
            layout,
            heap: ImageHeap::new(),
            sets: BlockAllocator::with_spare(SETS_PER_POOL),
            waiting: Vec::new(),
            barriers: Vec::new(),
        }
    }

    pub(crate) fn make(&mut self, size: [u32; 2], format: vk::Format) -> Result<Texture, Error> {
        self.make_for(size, format, vk::ImageUsageFlags::TRANSFER_DST)
    }

    pub(crate) fn make_canvas(
        &mut self,
        size: [u32; 2],
        format: vk::Format,
        pass: &RenderPass,
    ) -> Result<Texture, Error> {
        let usage = vk::ImageUsageFlags::COLOR_ATTACHMENT;
        let mut canvas = self.make_for(size, format, usage)?;
        let view = canvas.image.create_view;
        canvas.framebuffer = Some(Framebuffer::new(&self.device, pass, view, size)?);
        Ok(canvas)
    }

    fn make_for(
        &mut self,
        size: [u32; 2],
        format: vk::Format,
        usage: vk::ImageUsageFlags,
    ) -> Result<Texture, Error> {
        let usage = vk::ImageUsageFlags::SAMPLED | usage;
        let image = Image::new(&self.device, &mut self.heap, size, format, usage)?;
        let (device, layout) = (&self.device, self.layout);
        let more = |_| Ok::<_, Error>((DescriptorSets::new(device, layout)?, SETS_PER_POOL));
        let set = self.sets.allocate(1, 1, |_| true, more)?;
        let texture = Texture {
            framebuffer: None,
            image,
            set,
            size,
            filled: false,
        };
        let infos = [vk::DescriptorImageInfo::default()
            .image_view(texture.image.create_view)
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

    pub(crate) fn upload(
        &mut self,
        texture: &mut Texture,
        region: TexelRegion,
        from: (vk::Buffer, u64),
    ) {
        self.waiting.push(PendingUpload {
            from,
            into: texture.image.handle,
            first: !std::mem::replace(&mut texture.filled, true),
            whole: [region.width, region.height] == texture.size,
            region,
        });
    }

    pub(crate) fn record(&mut self, commands: vk::CommandBuffer) {
        if self.waiting.is_empty() {
            return;
        }
        self.record_layout_for_copies(commands);
        for (index, copy) in self.waiting.iter().enumerate() {
            let needs_clear = copy.first && !copy.whole;
            if needs_clear {
                self.record_clear(commands, copy.into);
            }
            let earlier = &self.waiting[..index];
            if needs_clear || earlier.iter().any(|earlier| earlier.into == copy.into) {
                self.record_write_barrier(commands);
            }
            self.record_copy(commands, copy);
        }
        self.record_layout_for_sampling(commands);
        self.waiting.clear();
    }

    // What was in it is read no more, by the frames before too.
    pub(crate) fn record_canvas_for_drawing(&mut self, commands: vk::CommandBuffer) {
        self.barriers.clear();
        self.record_barriers(commands, SAMPLING, DRAWING);
    }

    pub(crate) fn record_canvas_for_sampling(
        &mut self,
        commands: vk::CommandBuffer,
        canvas: &Texture,
    ) {
        let drawn = vk::ImageMemoryBarrier::default()
            .image(canvas.image.handle)
            .subresource_range(WHOLE_IMAGE)
            .old_layout(vk::ImageLayout::COLOR_ATTACHMENT_OPTIMAL)
            .new_layout(vk::ImageLayout::SHADER_READ_ONLY_OPTIMAL)
            .src_access_mask(vk::AccessFlags::COLOR_ATTACHMENT_WRITE)
            .dst_access_mask(vk::AccessFlags::SHADER_READ)
            .src_queue_family_index(vk::QUEUE_FAMILY_IGNORED)
            .dst_queue_family_index(vk::QUEUE_FAMILY_IGNORED);
        self.barriers.clear();
        self.barriers.push(drawn);
        self.record_barriers(commands, DRAWING, SAMPLING);
    }

    fn record_layout_for_copies(&mut self, commands: vk::CommandBuffer) {
        self.barriers.clear();
        for copy in &self.waiting {
            if self.barriers.iter().any(|made| made.image == copy.into) {
                continue;
            }
            let old_layout = if copy.first {
                vk::ImageLayout::UNDEFINED
            } else {
                vk::ImageLayout::SHADER_READ_ONLY_OPTIMAL
            };
            let barrier = vk::ImageMemoryBarrier::default()
                .image(copy.into)
                .subresource_range(WHOLE_IMAGE)
                .old_layout(old_layout)
                .new_layout(COPY_LAYOUT)
                .dst_access_mask(vk::AccessFlags::TRANSFER_WRITE)
                .src_queue_family_index(vk::QUEUE_FAMILY_IGNORED)
                .dst_queue_family_index(vk::QUEUE_FAMILY_IGNORED);
            self.barriers.push(barrier);
        }
        self.record_barriers(commands, SAMPLING, COPYING);
    }

    fn record_layout_for_sampling(&mut self, commands: vk::CommandBuffer) {
        for barrier in &mut self.barriers {
            barrier.old_layout = COPY_LAYOUT;
            barrier.new_layout = vk::ImageLayout::SHADER_READ_ONLY_OPTIMAL;
            barrier.src_access_mask = vk::AccessFlags::TRANSFER_WRITE;
            barrier.dst_access_mask = vk::AccessFlags::SHADER_READ;
        }
        self.record_barriers(commands, COPYING, SAMPLING);
    }

    fn record_barriers(
        &self,
        commands: vk::CommandBuffer,
        from: vk::PipelineStageFlags,
        to: vk::PipelineStageFlags,
    ) {
        let flags = vk::DependencyFlags::empty();
        let handle = &self.device.handle;
        // SAFETY: the buffer is recording, and the images live until the frame is done.
        unsafe {
            handle.cmd_pipeline_barrier(commands, from, to, flags, &[], &[], &self.barriers);
        };
    }

    fn record_write_barrier(&self, commands: vk::CommandBuffer) {
        let flags = vk::DependencyFlags::empty();
        let barriers = [vk::MemoryBarrier::default()
            .src_access_mask(vk::AccessFlags::TRANSFER_WRITE)
            .dst_access_mask(vk::AccessFlags::TRANSFER_WRITE)];
        let handle = &self.device.handle;
        // SAFETY: the buffer is recording.
        unsafe {
            handle.cmd_pipeline_barrier(commands, COPYING, COPYING, flags, &barriers, &[], &[]);
        };
    }

    fn record_clear(&self, commands: vk::CommandBuffer, image: vk::Image) {
        let color = vk::ClearColorValue::default();
        let handle = &self.device.handle;
        // SAFETY: the buffer is recording, and the image is in this layout.
        unsafe {
            handle.cmd_clear_color_image(commands, image, COPY_LAYOUT, &color, &[WHOLE_IMAGE]);
        };
    }

    fn record_copy(&self, commands: vk::CommandBuffer, copy: &PendingUpload) {
        let (buffer, offset) = copy.from;
        let region = vk::BufferImageCopy::default()
            .buffer_offset(offset)
            .image_subresource(vk::ImageSubresourceLayers {
                aspect_mask: vk::ImageAspectFlags::COLOR,
                mip_level: 0,
                base_array_layer: 0,
                layer_count: 1,
            })
            .image_offset(vk::Offset3D {
                x: copy.region.x as i32,
                y: copy.region.y as i32,
                z: 0,
            })
            .image_extent(vk::Extent3D {
                width: copy.region.width,
                height: copy.region.height,
                depth: 1,
            });
        let handle = &self.device.handle;
        // SAFETY: the buffer has all the rows, and the region is inside the image, which is in this
        // layout.
        unsafe {
            handle.cmd_copy_buffer_to_image(commands, buffer, copy.into, COPY_LAYOUT, &[region]);
        };
    }

    pub(crate) fn trim(&mut self) {
        self.sets.trim();
        self.heap.trim();
    }

    pub(crate) fn free(&mut self) {
        self.waiting.clear();
        self.sets.free_empty();
        self.heap.free();
    }
}
