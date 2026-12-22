//! Buffers the CPU writes in place, and images only the GPU sees.

use std::ptr::NonNull;
use std::sync::Arc;

use ash::vk;

use crate::blocks::{Blocks, Part};
use crate::gpu::{Device, Error};

/// The length of the memory small images share; one of a quarter of it or more has its own.
const IMAGE_BLOCK: u64 = 1 << 20;
/// Bytes that share a buffer on their way to the GPU's own memory; more than that has its own.
const STAGING: u64 = 128 << 10;
/// What the start of each copy is a multiple of, enough for the format of any texel.
const STAGING_ALIGN: u64 = 16;

pub(crate) struct Memory {
    device: Arc<Device>,
    handle: vk::DeviceMemory,
    kind: u32,
}

impl Memory {
    fn new(device: &Arc<Device>, size: u64, kind: u32) -> Result<Self, Error> {
        let info = vk::MemoryAllocateInfo::default()
            .allocation_size(size)
            .memory_type_index(kind);
        // SAFETY: the kind of memory is one of the device's.
        let handle = unsafe { device.handle.allocate_memory(&info, None)? };
        Ok(Self {
            device: Arc::clone(device),
            handle,
            kind,
        })
    }
}

impl Drop for Memory {
    fn drop(&mut self) {
        // SAFETY: a buffer or an image is destroyed before the memory it holds.
        unsafe { self.device.handle.free_memory(self.handle, None) };
    }
}

/// Memory the CPU and the GPU both see, mapped for as long as it lives.
pub(crate) struct Buffer {
    device: Arc<Device>,
    pub(crate) handle: vk::Buffer,
    memory: Option<Memory>,
    contents: NonNull<u8>,
    size: usize,
}

// SAFETY: `contents` points at memory the buffer owns, which any thread may reach.
unsafe impl Send for Buffer {}
// SAFETY: writing is up to who knows that the GPU does not read, as `write` says.
unsafe impl Sync for Buffer {}

impl Buffer {
    /// A buffer to write to, or one to read from when the CPU's caches should hold it.
    pub(crate) fn new(
        device: &Arc<Device>,
        size: u64,
        usage: vk::BufferUsageFlags,
        read: bool,
    ) -> Result<Self, Error> {
        use vk::MemoryPropertyFlags as Flags;

        let info = vk::BufferCreateInfo::default().size(size).usage(usage);
        // SAFETY: the buffer goes before the device, which it holds.
        let handle = unsafe { device.handle.create_buffer(&info, None)? };
        let mut buffer = Self {
            device: Arc::clone(device),
            handle,
            memory: None,
            contents: NonNull::dangling(),
            size: 0,
        };
        // SAFETY: the buffer was just made on this device.
        let needs = unsafe { device.handle.get_buffer_memory_requirements(handle) };
        let wished = match read {
            true => Flags::HOST_CACHED,
            false => Flags::DEVICE_LOCAL,
        };
        let shared = Flags::HOST_VISIBLE | Flags::HOST_COHERENT;
        let kind = (device.memory_kind(needs.memory_type_bits, shared, wished))
            .ok_or(Error::Memory("a buffer"))?;
        let memory = Memory::new(device, needs.size, kind)?;
        // SAFETY: the memory is of a kind and a size the buffer takes, and nothing else uses it.
        unsafe { device.handle.bind_buffer_memory(handle, memory.handle, 0)? };
        // SAFETY: the memory is of a kind the CPU sees, and it is mapped only here.
        let contents = unsafe {
            let flags = vk::MemoryMapFlags::empty();
            (device.handle).map_memory(memory.handle, 0, vk::WHOLE_SIZE, flags)?
        };
        buffer.contents = NonNull::new(contents.cast()).ok_or(Error::Memory("a buffer"))?;
        buffer.size = size as usize;
        buffer.memory = Some(memory);
        Ok(buffer)
    }

    /// Writes where the GPU is not reading, nor will before the next submission.
    pub(crate) fn write(&self, offset: usize, bytes: &[u8]) {
        assert!(
            offset + bytes.len() <= self.size,
            "write past the end of a GPU buffer"
        );
        // SAFETY: `contents` points at `size` mapped bytes, and the range was just checked.
        unsafe {
            let to = self.contents.as_ptr().add(offset);
            std::ptr::copy_nonoverlapping(bytes.as_ptr(), to, bytes.len());
        }
    }

    /// A copy of the whole buffer, once the GPU is done writing to it.
    pub(crate) fn read(&self) -> Vec<u8> {
        // SAFETY: `contents` points at `size` mapped bytes, written by the GPU before this.
        unsafe { std::slice::from_raw_parts(self.contents.as_ptr(), self.size) }.to_vec()
    }
}

impl Drop for Buffer {
    fn drop(&mut self) {
        // SAFETY: `Frames` keeps a buffer until no frame uses it.
        unsafe { self.device.handle.destroy_buffer(self.handle, None) };
    }
}

/// Buffers for what the GPU copies elsewhere by itself, in the order of its frames.
pub(crate) struct Staging {
    device: Arc<Device>,
    blocks: Blocks<Buffer>,
}

impl Staging {
    pub(crate) fn new(device: &Arc<Device>) -> Self {
        Self {
            device: Arc::clone(device),
            blocks: Blocks::sparing(STAGING),
        }
    }

    pub(crate) fn part(&mut self, bytes: u64) -> Result<Part<Buffer>, Error> {
        let device = &self.device;
        self.blocks.part(
            bytes,
            STAGING_ALIGN,
            |_| true,
            |_| {
                let size = bytes.max(STAGING);
                let usage = vk::BufferUsageFlags::TRANSFER_SRC;
                Ok((Buffer::new(device, size, usage, false)?, size))
            },
        )
    }

    pub(crate) fn trim(&mut self) {
        self.blocks.trim();
    }

    pub(crate) fn release(&mut self) {
        self.blocks.release();
    }

    /// Bytes of memory held, in use or not.
    pub(crate) fn bytes(&self) -> u64 {
        self.blocks.units()
    }
}

/// The memory images are made in.
pub(crate) struct ImageHeap(Blocks<Memory>);

impl ImageHeap {
    pub(crate) fn new() -> Self {
        Self(Blocks::sparing(0))
    }

    pub(crate) fn trim(&mut self) {
        self.0.trim();
    }

    pub(crate) fn release(&mut self) {
        self.0.release();
    }

    /// Bytes of memory held, in use or not.
    pub(crate) fn bytes(&self) -> u64 {
        self.0.units()
    }

    fn part(
        &mut self,
        device: &Arc<Device>,
        needs: vk::MemoryRequirements,
    ) -> Result<Part<Memory>, Error> {
        let local = vk::MemoryPropertyFlags::DEVICE_LOCAL;
        let kind = (device.memory_kind(needs.memory_type_bits, local, local))
            .ok_or(Error::Memory("an image"))?;
        self.0.part(
            needs.size,
            needs.alignment,
            |memory| memory.kind == kind,
            |_| {
                let size = match needs.size >= IMAGE_BLOCK / 4 {
                    true => needs.size,
                    false => IMAGE_BLOCK,
                };
                Ok((Memory::new(device, size, kind)?, size))
            },
        )
    }
}

/// Texels in memory of the GPU's own, and the view that shaders and passes take.
pub(crate) struct Image {
    device: Arc<Device>,
    pub(crate) handle: vk::Image,
    pub(crate) view: vk::ImageView,
    memory: Option<Part<Memory>>,
}

impl Image {
    pub(crate) fn new(
        device: &Arc<Device>,
        heap: &mut ImageHeap,
        [width, height]: [u32; 2],
        format: vk::Format,
        usage: vk::ImageUsageFlags,
    ) -> Result<Self, Error> {
        let info = vk::ImageCreateInfo::default()
            .image_type(vk::ImageType::TYPE_2D)
            .format(format)
            .extent(vk::Extent3D {
                width,
                height,
                depth: 1,
            })
            .mip_levels(1)
            .array_layers(1)
            .samples(vk::SampleCountFlags::TYPE_1)
            .tiling(vk::ImageTiling::OPTIMAL)
            .usage(usage);
        // SAFETY: the image goes before the device, which it holds.
        let handle = unsafe { device.handle.create_image(&info, None)? };
        let mut image = Self {
            device: Arc::clone(device),
            handle,
            view: vk::ImageView::null(),
            memory: None,
        };
        // SAFETY: the image was just made on this device.
        let needs = unsafe { device.handle.get_image_memory_requirements(handle) };
        let memory = heap.part(device, needs)?;
        // SAFETY: the part has the size, the alignment and the kind the image takes.
        unsafe { (device.handle).bind_image_memory(handle, memory.handle, memory.start())? };
        image.memory = Some(memory);
        image.view = view(device, handle, format)?;
        Ok(image)
    }
}

impl Drop for Image {
    fn drop(&mut self) {
        // SAFETY: `Frames` keeps an image until no frame uses it.
        unsafe {
            self.device.handle.destroy_image_view(self.view, None);
            self.device.handle.destroy_image(self.handle, None);
        }
    }
}

/// All of a color image, for whoever destroys the view before the image.
pub(crate) fn view(
    device: &Device,
    image: vk::Image,
    format: vk::Format,
) -> Result<vk::ImageView, Error> {
    let info = vk::ImageViewCreateInfo::default()
        .image(image)
        .view_type(vk::ImageViewType::TYPE_2D)
        .format(format)
        .subresource_range(WHOLE);
    // SAFETY: the image is alive, of this format and made on this device.
    Ok(unsafe { device.handle.create_image_view(&info, None)? })
}

/// The one level and the one layer of a color image.
pub(crate) const WHOLE: vk::ImageSubresourceRange = vk::ImageSubresourceRange {
    aspect_mask: vk::ImageAspectFlags::COLOR,
    base_mip_level: 0,
    level_count: 1,
    base_array_layer: 0,
    layer_count: 1,
};
