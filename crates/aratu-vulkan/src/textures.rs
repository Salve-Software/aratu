//! The glyph atlas and the images on the GPU, and the texels on their way there.

use std::sync::Arc;

use aratu_render::SyncStats;
use aratu_scene::{Atlas, Images};
use ash::vk;

use crate::blocks::{Blocks, Part};
use crate::frames::{Frames, Retired};
use crate::gpu::{Device, Error};
use crate::memory::{Buffer, Image, ImageHeap, WHOLE};

/// Bytes of the memory that texels go through; more than that goes through memory of its own.
const STAGING: u64 = 128 << 10;
/// What the start of each copy is a multiple of, enough for the format of any texel.
const STAGING_ALIGN: u64 = 16;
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

struct GlyphAtlas {
    texture: Texture,
    size: (u32, u32),
    generation: u32,
}

pub(crate) struct Textures {
    device: Arc<Device>,
    layout: vk::DescriptorSetLayout,
    heap: ImageHeap,
    sets: Blocks<Sets>,
    staging: Blocks<Buffer>,
    waiting: Vec<Copy>,
    barriers: Vec<vk::ImageMemoryBarrier<'static>>,
    atlas: Option<GlyphAtlas>,
    images: Vec<Option<(u32, Texture)>>,
    removals: u64,
}

impl Textures {
    /// `layout` is of a set with an image and a sampler, and outlives this.
    pub(crate) fn new(device: &Arc<Device>, layout: vk::DescriptorSetLayout) -> Self {
        Self {
            device: Arc::clone(device),
            layout,
            heap: ImageHeap::new(),
            sets: Blocks::sparing(SETS),
            staging: Blocks::sparing(STAGING),
            waiting: Vec::new(),
            barriers: Vec::new(),
            atlas: None,
            images: Vec::new(),
            removals: 0,
        }
    }

    pub(crate) fn atlas(&mut self) -> Option<&mut Texture> {
        self.atlas.as_mut().map(|atlas| &mut atlas.texture)
    }

    /// The texture of the image in `slot`, once `sync_images` made it.
    pub(crate) fn image(&mut self, slot: u32) -> Option<&mut Texture> {
        let (_, texture) = self.images.get_mut(slot as usize)?.as_mut()?;
        Some(texture)
    }

    /// Whether images were removed that still have a texture.
    pub(crate) fn is_behind(&self, images: &Images) -> bool {
        self.removals != images.removals()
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

    /// Leaves the texels of part of a texture ready to go with the next frame.
    fn fill<'a>(
        &mut self,
        texture: &mut Texture,
        at: [u32; 2],
        size: [u32; 2],
        rows: impl ExactSizeIterator<Item = &'a [u8]>,
        frames: &Frames,
    ) -> Result<u64, Error> {
        let mut rows = rows.peekable();
        let row_bytes = rows.peek().map_or(0, |row| row.len());
        let bytes = (row_bytes * rows.len()) as u64;
        let device = &self.device;
        let from = self.staging.part(
            bytes,
            STAGING_ALIGN,
            |_| true,
            |_| {
                let size = bytes.max(STAGING);
                let usage = vk::BufferUsageFlags::TRANSFER_SRC;
                Ok::<_, Error>((Buffer::new(device, size, usage, false)?, size))
            },
        )?;
        for (index, row) in rows.enumerate() {
            from.write(from.start() as usize + index * row_bytes, row);
        }
        self.waiting.push(Copy {
            from,
            into: texture.image.handle,
            first: !std::mem::replace(&mut texture.filled, true),
            whole: size == texture.size,
            at,
            size,
        });
        texture.used = frames.next();
        Ok(bytes)
    }

    /// Drops the textures of removed images and makes one for each image `shown` that has none.
    pub(crate) fn sync_images(
        &mut self,
        images: &Images,
        shown: impl Iterator<Item = u32>,
        frames: &mut Frames,
        stats: &mut SyncStats,
    ) -> Result<(), Error> {
        if self.is_behind(images) {
            self.removals = images.removals();
            for (slot, made) in self.images.iter_mut().enumerate() {
                let current = images.slot(slot as u32).map(|(generation, _)| generation);
                if let Some((_, gone)) = made.take_if(|(made, _)| Some(*made) != current) {
                    gone.retire(frames);
                }
            }
        }
        for slot in shown {
            let Some((generation, image)) = images.slot(slot) else {
                continue;
            };
            let at = slot as usize;
            if at >= self.images.len() {
                self.images.resize_with(at + 1, || None);
            }
            if self.images[at].is_some() {
                continue;
            }
            let size = [image.width(), image.height()];
            let mut texture = self.make(size, vk::Format::R8G8B8A8_UNORM)?;
            let all = std::iter::once(image.pixels());
            stats.add(self.fill(&mut texture, [0, 0], size, all, frames)?);
            self.images[at] = Some((generation, texture));
        }
        Ok(())
    }

    /// Brings the glyphs that changed, to another texture when the atlas grew or was packed.
    pub(crate) fn sync_atlas(
        &mut self,
        atlas: &mut Atlas,
        frames: &mut Frames,
        stats: &mut SyncStats,
    ) -> Result<(), Error> {
        if atlas.is_empty() {
            return Ok(());
        }
        let (size, generation) = (atlas.size(), atlas.generation());
        let (width, height) = size;
        let same = |made: &GlyphAtlas| (made.size, made.generation) == (size, generation);
        if !self.atlas.as_ref().is_some_and(same) {
            let texture = self.make([width, height], vk::Format::R8_UNORM)?;
            let fresh = GlyphAtlas {
                texture,
                size,
                generation,
            };
            if let Some(old) = self.atlas.replace(fresh) {
                old.texture.retire(frames);
            }
            atlas.invalidate();
        }
        let Some(region) = atlas.take_dirty() else {
            return Ok(());
        };
        let Some(mut target) = self.atlas.take() else {
            return Ok(());
        };
        let rows = (region.y..region.y + region.height).map(|y| {
            let first = (y * width + region.x) as usize;
            &atlas.pixels()[first..first + region.width as usize]
        });
        let (at, size) = ([region.x, region.y], [region.width, region.height]);
        let filled = self.fill(&mut target.texture, at, size, rows, frames);
        self.atlas = Some(target);
        stats.add(filled?);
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

    /// Gives back the memory that no texture nor copy is in.
    pub(crate) fn trim(&mut self) {
        self.sets.trim();
        self.staging.trim();
        self.heap.trim();
    }

    /// Lets go of the atlas, the images, the texels on their way and the memory they were in.
    pub(crate) fn release(&mut self) {
        self.waiting.clear();
        self.atlas = None;
        self.images.clear();
        self.sets.release();
        self.staging.release();
        self.heap.release();
    }

    /// Bytes of the textures' memory and of the texels on their way, in use or not.
    pub(crate) fn bytes(&self) -> u64 {
        self.heap.bytes() + self.staging.units()
    }
}
