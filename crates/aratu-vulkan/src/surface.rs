//! What frames are drawn in.

use std::sync::Arc;

use ash::vk;

use crate::gpu::{Device, Error};
use crate::pipelines::Pass;
use crate::turn::Turn;

/// An image as the target of a pass.
pub(crate) struct Framebuffer {
    device: Arc<Device>,
    pub(crate) handle: vk::Framebuffer,
}

impl Framebuffer {
    pub(crate) fn new(
        device: &Arc<Device>,
        pass: &Pass,
        view: vk::ImageView,
        [width, height]: [u32; 2],
    ) -> Result<Self, Error> {
        let views = [view];
        let info = vk::FramebufferCreateInfo::default()
            .render_pass(pass.handle)
            .attachments(&views)
            .width(width)
            .height(height)
            .layers(1);
        // SAFETY: the view is of an image of this size and of the format of the pass.
        let handle = unsafe { device.handle.create_framebuffer(&info, None)? };
        Ok(Self {
            device: Arc::clone(device),
            handle,
        })
    }
}

impl Drop for Framebuffer {
    fn drop(&mut self) {
        // SAFETY: who holds a framebuffer waits for the frames drawn in it before letting it go.
        unsafe { self.device.handle.destroy_framebuffer(self.handle, None) };
    }
}

/// What a frame is drawn in, and what the GPU waits for and signals around it.
pub struct Frame {
    pub(crate) framebuffer: vk::Framebuffer,
    pub(crate) pass: vk::RenderPass,
    pub(crate) size: [u32; 2],
    pub(crate) turn: Turn,
    pub(crate) ready: Option<vk::Semaphore>,
    pub(crate) drawn: Option<vk::Semaphore>,
}
