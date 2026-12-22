use std::sync::Arc;

use ash::{khr, vk};
use raw_window_handle::{HasWindowHandle, RawWindowHandle};

use crate::gpu::{Device, Error};
use crate::memory::create_view;
use crate::pipelines::RenderPass;
use crate::quads::QuadRenderer;
use crate::rotation::Rotation;

// One on screen, one queued and one to draw in.
const MIN_IMAGES: u32 = 3;
// Every Android window supports it, and asking for the list takes 20 ms. The format has no sRGB
// curve because blending is done in gamma space.
const SURFACE_FORMAT: vk::SurfaceFormatKHR = vk::SurfaceFormatKHR {
    format: QuadRenderer::FORMAT,
    color_space: vk::ColorSpaceKHR::SRGB_NONLINEAR,
};
const ACQUIRE_TIMEOUT_NS: u64 = 1_000_000_000;

pub(crate) struct Framebuffer {
    device: Arc<Device>,
    pub(crate) handle: vk::Framebuffer,
}

impl Framebuffer {
    pub(crate) fn new(
        device: &Arc<Device>,
        pass: &RenderPass,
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

/// The image a frame is drawn in and its semaphores.
pub struct Frame {
    pub(crate) framebuffer: vk::Framebuffer,
    pub(crate) pass: vk::RenderPass,
    pub(crate) size: [u32; 2],
    pub(crate) turn: Rotation,
    pub(crate) ready: Option<vk::Semaphore>,
    pub(crate) drawn: Option<vk::Semaphore>,
}

/// The result of asking for the next frame: draw, ask again, or wait for the next event.
pub enum Acquired {
    Frame(Frame),
    Retry,
    Skip,
}

struct Semaphore {
    device: Arc<Device>,
    handle: vk::Semaphore,
}

impl Semaphore {
    fn new(device: &Arc<Device>) -> Result<Self, Error> {
        let info = vk::SemaphoreCreateInfo::default();
        // SAFETY: the semaphore goes before the device, which it holds.
        let handle = unsafe { device.handle.create_semaphore(&info, None)? };
        Ok(Self {
            device: Arc::clone(device),
            handle,
        })
    }
}

impl Drop for Semaphore {
    fn drop(&mut self) {
        // SAFETY: a chain waits for the GPU before it lets go of its semaphores.
        unsafe { self.device.handle.destroy_semaphore(self.handle, None) };
    }
}

struct SwapchainImage {
    framebuffer: Framebuffer,
    view: vk::ImageView,
    ready: Semaphore,
    drawn: Semaphore,
}

impl Drop for SwapchainImage {
    fn drop(&mut self) {
        // SAFETY: a chain waits for the GPU before it lets go of its images.
        unsafe { (self.framebuffer.device.handle).destroy_image_view(self.view, None) };
    }
}

struct Swapchain {
    images: Vec<SwapchainImage>,
    spare: Semaphore,
    size: [u32; 2],
    transform: vk::SurfaceTransformFlagsKHR,
    turn: Rotation,
    held: Option<usize>,
    functions: khr::swapchain::Device,
    handle: vk::SwapchainKHR,
}

impl Drop for Swapchain {
    fn drop(&mut self) {
        self.spare.device.wait_idle();
        // SAFETY: the GPU was just waited for, and what was made on the images holds no other.
        unsafe { self.functions.destroy_swapchain(self.handle, None) };
    }
}

struct Surface {
    functions: khr::surface::Instance,
    handle: vk::SurfaceKHR,
    device: Arc<Device>,
}

impl Surface {
    fn new(device: &Arc<Device>, window: &impl HasWindowHandle) -> Result<Self, Error> {
        let window = window.window_handle().map(|handle| handle.as_raw());
        let (true, Ok(RawWindowHandle::AndroidNdk(window))) = (device.can_present(), window) else {
            return Err(Error::UnsupportedWindow);
        };
        let (entry, instance) = (device.entry(), device.instance());
        let android = khr::android_surface::Instance::new(entry, instance);
        let info = vk::AndroidSurfaceCreateInfoKHR::default()
            .window(window.a_native_window.as_ptr().cast());
        // SAFETY: the window is alive, and the surface keeps it so.
        let handle = unsafe { android.create_android_surface(&info, None)? };
        Ok(Self {
            functions: khr::surface::Instance::new(entry, instance),
            handle,
            device: Arc::clone(device),
        })
    }

    fn capabilities(&self) -> Result<vk::SurfaceCapabilitiesKHR, Error> {
        let physical = self.device.physical;
        // SAFETY: the surface and the physical device come from the same instance.
        Ok(unsafe {
            (self.functions).get_physical_device_surface_capabilities(physical, self.handle)?
        })
    }
}

impl Drop for Surface {
    fn drop(&mut self) {
        // SAFETY: the chain made on the surface is dropped before it.
        unsafe { self.functions.destroy_surface(self.handle, None) };
    }
}

fn rotation_of(transform: vk::SurfaceTransformFlagsKHR) -> Option<Rotation> {
    use vk::SurfaceTransformFlagsKHR as Flags;

    match transform {
        Flags::IDENTITY => Some(Rotation::None),
        Flags::ROTATE_90 => Some(Rotation::Quarter),
        Flags::ROTATE_180 => Some(Rotation::Half),
        Flags::ROTATE_270 => Some(Rotation::ThreeQuarters),
        _ => None,
    }
}

/// Shows frames in a window, already rotated to match the display.
pub struct RenderSurface {
    chain: Option<Swapchain>,
    size: [u32; 2],
    translucent: bool,
    stale: bool,
    doubted: bool,
    pass: RenderPass,
    surface: Surface,
    device: Arc<Device>,
    _window: Box<dyn Send>,
}

impl RenderSurface {
    /// Creates the swapchain of a window of this size.
    pub fn new(
        quads: &QuadRenderer,
        window: impl HasWindowHandle + Send + 'static,
        width: u32,
        height: u32,
    ) -> Result<Self, Error> {
        let device = Arc::clone(&quads.gpu().0);
        let surface = Surface::new(&device, &window)?;
        let mut made = Self {
            chain: None,
            size: [width, height],
            translucent: false,
            stale: true,
            doubted: false,
            pass: RenderPass::new(
                &device,
                SURFACE_FORMAT.format,
                vk::ImageLayout::PRESENT_SRC_KHR,
            )?,
            surface,
            device,
            _window: Box::new(window),
        };
        made.recreate_if_needed()?;
        Ok(made)
    }

    pub fn size(&self) -> (u32, u32) {
        self.size.into()
    }

    /// Returns how many frames may be queued while one is drawn and another shown.
    pub fn max_queued(&self) -> usize {
        let images = self.chain.as_ref().map_or(0, |chain| chain.images.len());
        images.saturating_sub(2)
    }

    pub fn resize(&mut self, width: u32, height: u32) {
        if width > 0 && height > 0 && self.size != [width, height] {
            self.size = [width, height];
            self.stale = true;
        }
    }

    /// Sets whether what is under the window shows through its transparent parts.
    pub fn set_translucent(&mut self, translucent: bool) {
        self.stale |= std::mem::replace(&mut self.translucent, translucent) != translucent;
    }

    fn recreate_if_needed(&mut self) -> Result<(), Error> {
        if !self.stale && !self.doubted {
            return Ok(());
        }
        let offered = self.surface.capabilities()?;
        let same = |chain: &Swapchain| chain.transform == offered.current_transform;
        self.stale |= !self.chain.as_ref().is_some_and(same);
        self.doubted = false;
        if !self.stale {
            return Ok(());
        }
        self.chain = None;
        self.chain = Some(self.chain(&offered)?);
        self.stale = false;
        Ok(())
    }

    fn chain(&self, offered: &vk::SurfaceCapabilitiesKHR) -> Result<Swapchain, Error> {
        let device = &self.device;
        let (turn, pre_transform) = match rotation_of(offered.current_transform) {
            Some(turn) => (turn, offered.current_transform),
            None => (Rotation::None, vk::SurfaceTransformFlagsKHR::IDENTITY),
        };
        let size = turn.rotate_size(self.size);
        let most = match offered.max_image_count {
            0 => u32::MAX,
            most => most,
        };
        let opaque = vk::CompositeAlphaFlagsKHR::OPAQUE;
        let is_opaque = !self.translucent && offered.supported_composite_alpha.contains(opaque);
        let info = vk::SwapchainCreateInfoKHR::default()
            .surface(self.surface.handle)
            .min_image_count(MIN_IMAGES.max(offered.min_image_count).min(most))
            .image_format(SURFACE_FORMAT.format)
            .image_color_space(SURFACE_FORMAT.color_space)
            .image_extent(vk::Extent2D {
                width: size[0],
                height: size[1],
            })
            .image_array_layers(1)
            .image_usage(vk::ImageUsageFlags::COLOR_ATTACHMENT)
            .pre_transform(pre_transform)
            .composite_alpha(match is_opaque {
                true => opaque,
                false => vk::CompositeAlphaFlagsKHR::INHERIT,
            })
            .present_mode(vk::PresentModeKHR::FIFO)
            .clipped(true);
        let functions = khr::swapchain::Device::new(device.instance(), &device.handle);
        let spare = Semaphore::new(device)?;
        // SAFETY: the surface is alive, no other chain is on it, and it offers what is asked.
        let handle = unsafe { functions.create_swapchain(&info, None)? };
        let mut chain = Swapchain {
            images: Vec::new(),
            spare,
            size,
            transform: offered.current_transform,
            turn,
            held: None,
            functions,
            handle,
        };
        // SAFETY: the chain was just made.
        for image in unsafe { chain.functions.get_swapchain_images(handle)? } {
            let (ready, drawn) = (Semaphore::new(device)?, Semaphore::new(device)?);
            let view = create_view(device, image, SURFACE_FORMAT.format)?;
            chain.images.push(SwapchainImage {
                framebuffer: Framebuffer::new(device, &self.pass, view, size)?,
                view,
                ready,
                drawn,
            });
        }
        Ok(chain)
    }

    /// Returns the next image to draw in; with vsync, blocks while all of them are queued.
    pub fn acquire(&mut self) -> Result<Acquired, Error> {
        self.recreate_if_needed()?;
        let Some(chain) = &mut self.chain else {
            return Ok(Acquired::Skip);
        };
        let at = match chain.held {
            Some(at) => at,
            None => {
                let (spare, none) = (chain.spare.handle, vk::Fence::null());
                // SAFETY: nothing waits for the spare semaphore, nor will signal it but this.
                let next = unsafe {
                    (chain.functions).acquire_next_image(
                        chain.handle,
                        ACQUIRE_TIMEOUT_NS,
                        spare,
                        none,
                    )
                };
                let at = match next {
                    Ok((at, suboptimal)) => {
                        self.doubted |= suboptimal;
                        at as usize
                    }
                    Err(vk::Result::TIMEOUT | vk::Result::NOT_READY) => return Ok(Acquired::Retry),
                    Err(vk::Result::ERROR_OUT_OF_DATE_KHR) => {
                        self.stale = true;
                        return Ok(Acquired::Retry);
                    }
                    Err(vk::Result::ERROR_SURFACE_LOST_KHR) => return Ok(Acquired::Skip),
                    Err(error) => return Err(error.into()),
                };
                std::mem::swap(&mut chain.spare, &mut chain.images[at].ready);
                chain.held = Some(at);
                at
            }
        };
        let image = &chain.images[at];
        Ok(Acquired::Frame(Frame {
            framebuffer: image.framebuffer.handle,
            pass: self.pass.handle,
            size: chain.size,
            turn: chain.turn,
            ready: Some(image.ready.handle),
            drawn: Some(image.drawn.handle),
        }))
    }

    /// Shows the frame from the last `acquire` once the GPU finishes it.
    pub fn present(&mut self) -> Result<(), Error> {
        self.show(false)
    }

    /// Shows a frame that the GPU has already finished.
    pub fn present_awaited(&mut self) -> Result<(), Error> {
        self.show(true)?;
        // SAFETY: only this thread uses the queue.
        unsafe { self.device.handle.queue_wait_idle(self.device.queue)? };
        Ok(())
    }

    fn show(&mut self, awaited: bool) -> Result<(), Error> {
        let Some(chain) = &mut self.chain else {
            return Ok(());
        };
        let Some(at) = chain.held.take() else {
            return Ok(());
        };
        let (chains, images) = ([chain.handle], [at as u32]);
        let drawn = [chain.images[at].drawn.handle];
        let info = vk::PresentInfoKHR::default()
            .wait_semaphores(&drawn[usize::from(awaited)..])
            .swapchains(&chains)
            .image_indices(&images);
        // SAFETY: the image was acquired, and a frame that is done or signals the semaphore was
        // submitted by the only thread that uses the queue.
        match unsafe { chain.functions.queue_present(self.device.queue, &info) } {
            Ok(suboptimal) => self.doubted |= suboptimal,
            Err(vk::Result::ERROR_OUT_OF_DATE_KHR | vk::Result::ERROR_SURFACE_LOST_KHR) => {
                self.stale = true;
            }
            Err(error) => return Err(error.into()),
        }
        Ok(())
    }
}
