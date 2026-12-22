use aratu_render::Changes;
use aratu_scene::Rgba;
use ash::vk;

use crate::gpu::{Error, Gpu};
use crate::memory::{Buffer, Image, ImageHeap, WHOLE};
use crate::pipelines::Pass;
use crate::quads::QuadRenderer;
use crate::surface::{Frame, Framebuffer};
use crate::turn::Turn;

/// The one of most windows, so that both show the same pixels.
const FORMAT: vk::Format = QuadRenderer::LIKELY;

/// An image to draw in and read back, in tests and screenshots, turned as a window's may be.
pub struct Offscreen {
    framebuffer: Framebuffer,
    pass: Pass,
    image: Image,
    pixels: Buffer,
    upright: [u32; 2],
    turn: Turn,
}

impl Offscreen {
    pub fn new(gpu: &Gpu, width: u32, height: u32, turn: Turn) -> Result<Self, Error> {
        let device = &gpu.0;
        let upright = [width, height];
        let size = turn.size(upright);
        let usage = vk::ImageUsageFlags::COLOR_ATTACHMENT | vk::ImageUsageFlags::TRANSFER_SRC;
        let image = Image::new(device, &mut ImageHeap::new(), size, FORMAT, usage)?;
        let pass = Pass::new(device, FORMAT, vk::ImageLayout::TRANSFER_SRC_OPTIMAL)?;
        let bytes = u64::from(width) * u64::from(height) * 4;
        Ok(Self {
            framebuffer: Framebuffer::new(device, &pass, image.view, size)?,
            pass,
            image,
            pixels: Buffer::new(device, bytes, vk::BufferUsageFlags::TRANSFER_DST, true)?,
            upright,
            turn,
        })
    }

    pub(crate) fn frame(&self) -> Frame {
        Frame {
            framebuffer: self.framebuffer.handle,
            pass: self.pass.handle,
            size: self.turn.size(self.upright),
            turn: self.turn,
            ready: None,
            drawn: None,
        }
    }

    /// Gives the GPU a frame of the scene with what changed, to be read later.
    pub fn draw(
        &self,
        quads: &mut QuadRenderer,
        clear: Rgba,
        changes: &mut Changes,
    ) -> Result<u32, Error> {
        quads.render(&self.frame(), clear, changes)
    }

    /// The RGBA rows of the last frame drawn, upright and top to bottom, once the GPU is done.
    pub fn read(&self, quads: &mut QuadRenderer) -> Result<Vec<u8>, Error> {
        let size = self.turn.size(self.upright);
        quads.finish_with(|device, commands| {
            let barrier = vk::ImageMemoryBarrier::default()
                .image(self.image.handle)
                .subresource_range(WHOLE)
                .old_layout(vk::ImageLayout::TRANSFER_SRC_OPTIMAL)
                .new_layout(vk::ImageLayout::TRANSFER_SRC_OPTIMAL)
                .src_access_mask(vk::AccessFlags::COLOR_ATTACHMENT_WRITE)
                .dst_access_mask(vk::AccessFlags::TRANSFER_READ)
                .src_queue_family_index(vk::QUEUE_FAMILY_IGNORED)
                .dst_queue_family_index(vk::QUEUE_FAMILY_IGNORED);
            let region = vk::BufferImageCopy::default()
                .image_subresource(vk::ImageSubresourceLayers {
                    aspect_mask: vk::ImageAspectFlags::COLOR,
                    mip_level: 0,
                    base_array_layer: 0,
                    layer_count: 1,
                })
                .image_extent(vk::Extent3D {
                    width: size[0],
                    height: size[1],
                    depth: 1,
                });
            let written = [vk::MemoryBarrier::default()
                .src_access_mask(vk::AccessFlags::TRANSFER_WRITE)
                .dst_access_mask(vk::AccessFlags::HOST_READ)];
            let (output, copying, reading) = (
                vk::PipelineStageFlags::COLOR_ATTACHMENT_OUTPUT,
                vk::PipelineStageFlags::TRANSFER,
                vk::PipelineStageFlags::HOST,
            );
            let none = vk::DependencyFlags::empty();
            // SAFETY: the buffer is recording, the pass left the image in this layout, and the
            // pixels have room for all of it.
            unsafe {
                device.cmd_pipeline_barrier(commands, output, copying, none, &[], &[], &[barrier]);
                device.cmd_copy_image_to_buffer(
                    commands,
                    self.image.handle,
                    vk::ImageLayout::TRANSFER_SRC_OPTIMAL,
                    self.pixels.handle,
                    &[region],
                );
                device.cmd_pipeline_barrier(commands, copying, reading, none, &written, &[], &[]);
            }
        })?;
        let turned = self.pixels.read();
        let [width, height] = self.upright;
        let mut pixels = Vec::with_capacity(turned.len());
        for (y, x) in (0..height).flat_map(|y| (0..width).map(move |x| (y, x))) {
            let [column, row, ..] = self.turn.rect([x, y, 1, 1], self.upright);
            let at = (row * size[0] + column) as usize * 4;
            pixels.extend_from_slice(&turned[at..at + 4]);
        }
        Ok(pixels)
    }
}
