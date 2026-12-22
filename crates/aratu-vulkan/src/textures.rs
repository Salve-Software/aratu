//! The glyph atlas and the images on the GPU, and the texels on their way there.

use std::sync::Arc;

use aratu_render::Changes;
use ash::vk;

use crate::blocks::{Blocks, Part};
use crate::frames::{Frames, Retired};
use crate::gpu::{Device, Error};
use crate::memory::{Buffer, Image, ImageHeap, Staging, WHOLE};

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

/// An image that shaders sample, the last frame that did, and whether texels were sent to it.
pub(crate) struct Texture {
    image: Image,
    set: Part<Sets>,
    size: [u32; 2],
    pub(crate) used: u64,
    filled: bool,
}

impl Texture {
    pub(crate) fn set(&self) -> vk::DescriptorSet {
        self.set.sets[self.set.start() as usize]
    }

    fn retire(self, frames: &mut Frames) {
        frames.retire(self.used, Retired::Texture(self));
    }

    /// Leaves texels, row after row, ready to go to a part of it with the next frame.
    fn fill(
        &mut self,
        at: [u32; 2],
        size: [u32; 2],
        texels: &[u8],
        frames: &Frames,
        staging: &mut Staging,
    ) -> Result<Copy, Error> {
        let from = staging.part(texels.len() as u64)?;
        from.write(from.start() as usize, texels);
        self.used = frames.next();
        Ok(Copy {
            from,
            into: self.image.handle,
            first: !std::mem::replace(&mut self.filled, true),
            whole: size == self.size,
            at,
            size,
        })
    }
}

/// Texels to be copied to all or part of an image, maybe its first, as the next frame starts.
struct Copy {
    from: Part<Buffer>,
    into: vk::Image,
    first: bool,
    whole: bool,
    at: [u32; 2],
    size: [u32; 2],
}

pub(crate) struct Textures {
    device: Arc<Device>,
    layout: vk::DescriptorSetLayout,
    heap: ImageHeap,
    sets: Blocks<Sets>,
    waiting: Vec<Copy>,
    barriers: Vec<vk::ImageMemoryBarrier<'static>>,
    atlas: Option<Texture>,
    images: Vec<Option<Texture>>,
}

impl Textures {
    /// `layout` is of a set with an image and a sampler, and outlives this.
    pub(crate) fn new(device: &Arc<Device>, layout: vk::DescriptorSetLayout) -> Self {
        Self {
            device: Arc::clone(device),
            layout,
            heap: ImageHeap::new(),
            sets: Blocks::sparing(SETS),
            waiting: Vec::new(),
            barriers: Vec::new(),
            atlas: None,
            images: Vec::new(),
        }
    }

    pub(crate) fn atlas(&mut self) -> Option<&mut Texture> {
        self.atlas.as_mut()
    }

    /// The texture of the image in `slot`, once `take` was told of it.
    pub(crate) fn image(&mut self, slot: u32) -> Option<&mut Texture> {
        self.images.get_mut(slot as usize)?.as_mut()
    }

    fn make(&mut self, size: [u32; 2], format: vk::Format) -> Result<Texture, Error> {
        let usage = vk::ImageUsageFlags::SAMPLED | vk::ImageUsageFlags::TRANSFER_DST;
        let image = Image::new(&self.device, &mut self.heap, size, format, usage)?;
        let (device, layout) = (&self.device, self.layout);
        let more = |_| Ok::<_, Error>((Sets::new(device, layout)?, SETS));
        let set = self.sets.part(1, 1, |_| true, more)?;
        let texture = Texture {
            image,
            set,
            size,
            used: 0,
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

    /// Lets go of the images that left, and brings the ones that come and the glyphs that changed.
    pub(crate) fn take(
        &mut self,
        changes: &Changes,
        frames: &mut Frames,
        staging: &mut Staging,
    ) -> Result<(), Error> {
        for slot in changes.gone() {
            let texture = self.images.get_mut(*slot as usize).and_then(Option::take);
            if let Some(gone) = texture {
                gone.retire(frames);
            }
        }
        for (slot, image) in changes.images() {
            let (at, size) = (*slot as usize, [image.width(), image.height()]);
            let mut texture = self.make(size, vk::Format::R8G8B8A8_UNORM)?;
            let copy = texture.fill([0, 0], size, image.pixels(), frames, staging)?;
            self.waiting.push(copy);
            if at >= self.images.len() {
                self.images.resize_with(at + 1, || None);
            }
            self.images[at] = Some(texture);
        }
        let Some(part) = changes.atlas() else {
            return Ok(());
        };
        if part.fresh {
            let texture = self.make(part.size.into(), vk::Format::R8_UNORM)?;
            if let Some(old) = self.atlas.replace(texture) {
                old.retire(frames);
            }
        }
        if let Some(atlas) = &mut self.atlas {
            let region = part.region;
            let (at, size) = ([region.x, region.y], [region.width, region.height]);
            let copy = atlas.fill(at, size, part.texels, frames, staging)?;
            self.waiting.push(copy);
        }
        Ok(())
    }

    /// Copies what is waiting, outside of any pass, and leaves it ready to be sampled.
    pub(crate) fn record(&mut self, commands: vk::CommandBuffer, frames: &mut Frames) {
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
        // SAFETY: the buffer is recording, and `Frames` keeps the images until the frame is done.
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
            let ([x, y], [width, height]) = (copy.at.map(|side| side as i32), copy.size);
            let region = vk::BufferImageCopy::default()
                .buffer_offset(copy.from.start())
                .image_subresource(vk::ImageSubresourceLayers {
                    aspect_mask: vk::ImageAspectFlags::COLOR,
                    mip_level: 0,
                    base_array_layer: 0,
                    layer_count: 1,
                })
                .image_offset(vk::Offset3D { x, y, z: 0 })
                .image_extent(vk::Extent3D {
                    width,
                    height,
                    depth: 1,
                });
            // SAFETY: the rows are packed in the part and the region is inside the image, which
            // the barriers above left in this layout.
            unsafe {
                let from = copy.from.handle;
                handle.cmd_copy_buffer_to_image(commands, from, copy.into, layout, &[region]);
            }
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
        let now = frames.next();
        for copy in self.waiting.drain(..) {
            frames.retire(now, Retired::Staging(copy.from));
        }
    }

    /// Gives back the memory that no texture is in.
    pub(crate) fn trim(&mut self) {
        self.sets.trim();
        self.heap.trim();
    }

    /// Lets go of the atlas, the images and the memory they were in.
    pub(crate) fn release(&mut self) {
        self.waiting.clear();
        self.atlas = None;
        self.images.clear();
        self.sets.release();
        self.heap.release();
    }

    /// Bytes of the textures' memory, in use or not.
    pub(crate) fn bytes(&self) -> u64 {
        self.heap.bytes()
    }
}
