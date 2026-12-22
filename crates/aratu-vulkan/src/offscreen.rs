use aratu_render::SceneChanges;
use aratu_scene::Rgba;
use ash::vk;

use crate::gpu::{Error, Gpu};
use crate::memory::{Buffer, Image, ImageHeap, WHOLE_IMAGE};
use crate::pipelines::RenderPass;
use crate::quads::QuadRenderer;
use crate::rotation::Rotation;
use crate::surface::{Frame, Framebuffer};

const FORMAT: vk::Format = QuadRenderer::FORMAT;

/// An image to draw in and read back, optionally rotated as a window's would be.
pub struct Offscreen {
    framebuffer: Framebuffer,
    pass: RenderPass,
    image: Image,
    pixels: Buffer,
    upright: [u32; 2],
    turn: Rotation,
}

impl Offscreen {
    pub fn new(gpu: &Gpu, width: u32, height: u32, turn: Rotation) -> Result<Self, Error> {
        let device = &gpu.0;
        let upright = [width, height];
        let size = turn.rotate_size(upright);
        let usage = vk::ImageUsageFlags::COLOR_ATTACHMENT | vk::ImageUsageFlags::TRANSFER_SRC;
        let image = Image::new(device, &mut ImageHeap::new(), size, FORMAT, usage)?;
        let pass = RenderPass::new(device, FORMAT, vk::ImageLayout::TRANSFER_SRC_OPTIMAL)?;
        let bytes = u64::from(width) * u64::from(height) * 4;
        Ok(Self {
            framebuffer: Framebuffer::new(device, &pass, image.create_view, size)?,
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
            size: self.turn.rotate_size(self.upright),
            turn: self.turn,
            ready: None,
            drawn: None,
        }
    }

    /// Submits a frame of the scene with its changes.
    pub fn draw(
        &self,
        quads: &mut QuadRenderer,
        clear: Rgba,
        changes: &mut SceneChanges,
    ) -> Result<u32, Error> {
        quads.render(&self.frame(), clear, changes, |_| true)
    }

    /// Waits for the last frame and returns its RGBA pixels, upright, top to bottom.
    pub fn read(&self, quads: &mut QuadRenderer) -> Result<Vec<u8>, Error> {
        let size = self.turn.rotate_size(self.upright);
        quads.submit_and_wait(|device, commands| {
            let barrier = vk::ImageMemoryBarrier::default()
                .image(self.image.handle)
                .subresource_range(WHOLE_IMAGE)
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
            let [column, row, ..] = self.turn.rotate_rect([x, y, 1, 1], self.upright);
            let at = (row * size[0] + column) as usize * 4;
            pixels.extend_from_slice(&turned[at..at + 4]);
        }
        Ok(pixels)
    }
}
