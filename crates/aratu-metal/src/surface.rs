use std::ptr::NonNull;

use aratu_render::{FrameStart, SyncStats, Viewport, WindowRenderer};
use aratu_scene::{Rgba, Scene};
use block2::RcBlock;
use objc2::Message;
use objc2::rc::{Retained, autoreleasepool};
use objc2::runtime::ProtocolObject;
use objc2_core_foundation::{CFDictionary, CFNumber, CFRetained, CFString, CFType};
use objc2_core_graphics::{CGColorSpace, kCGColorSpaceSRGB};
use objc2_io_surface::{
    IOSurfaceLockOptions, IOSurfaceRef, kIOSurfaceBytesPerElement, kIOSurfaceColorSpace,
    kIOSurfaceHeight, kIOSurfacePixelFormat, kIOSurfaceWidth,
};
use objc2_metal::{
    MTLCommandBuffer, MTLCommandQueue, MTLDevice, MTLPixelFormat, MTLTexture, MTLTextureDescriptor,
    MTLTextureUsage,
};
use objc2_quartz_core::{CALayer, CATransaction};
use raw_window_handle::RawWindowHandle;

use crate::gpu::{Commands, Error, Gpu, is_done};
use crate::host::host_layer;
use crate::quads::{Pipelines, QuadRenderer};

const BGRA: i32 = i32::from_be_bytes(*b"BGRA");
// One on screen, one queued and one to draw in.
const MAX_SURFACES: usize = 3;

pub(crate) fn bgra_surface(width: u32, height: u32) -> Option<CFRetained<IOSurfaceRef>> {
    let numbers = [width as i32, height as i32, 4, BGRA].map(CFNumber::new_i32);
    // SAFETY: IOSurface exports these as immutable string constants.
    let keys: [&CFString; 4] = unsafe {
        [
            kIOSurfaceWidth,
            kIOSurfaceHeight,
            kIOSurfaceBytesPerElement,
            kIOSurfacePixelFormat,
        ]
    };
    let values = numbers.each_ref().map(|number| &**number);
    let properties = CFDictionary::from_slices(&keys, &values);
    // SAFETY: the dictionary holds only documented keys, each with the number it expects.
    let surface = unsafe { IOSurfaceRef::new(properties.as_opaque()) }?;
    // SAFETY: CoreGraphics exports the name as an immutable string constant.
    let srgb = CGColorSpace::with_name(Some(unsafe { kCGColorSpaceSRGB }));
    if let Some(profile) = srgb.and_then(|space| space.property_list()) {
        // SAFETY: this key takes the property list of a color space, which `profile` is.
        unsafe { surface.set_value(kIOSurfaceColorSpace, &profile) };
    }
    Some(surface)
}

#[cfg(not(stills))]
pub(crate) fn surface_of(image: &aratu_scene::Image) -> Option<CFRetained<IOSurfaceRef>> {
    let surface = bgra_surface(image.width(), image.height())?;
    let options = IOSurfaceLockOptions::empty();
    // SAFETY: a null seed is allowed.
    if unsafe { surface.lock(options, std::ptr::null_mut()) } != 0 {
        return None;
    }
    let stride = surface.bytes_per_row();
    let base: NonNull<u8> = surface.base_address().cast();
    let pixels = image.pixels();
    let rows = pixels.chunks_exact(image.width() as usize * 4);
    for (row, texels) in rows.enumerate() {
        // SAFETY: the locked surface has a row of `stride` bytes for each one of the image, which is
        // as wide.
        let line = unsafe {
            std::slice::from_raw_parts_mut(base.as_ptr().add(row * stride), texels.len())
        };
        for (to, from) in line.chunks_exact_mut(4).zip(texels.chunks_exact(4)) {
            to.copy_from_slice(&[from[2], from[1], from[0], from[3]]);
        }
    }
    // SAFETY: the surface was locked above with these same options.
    unsafe { surface.unlock(options, std::ptr::null_mut()) };
    Some(surface)
}

/// An `IOSurface` that Core Animation can show, and the texture that draws into it.
pub struct SurfaceTarget {
    surface: CFRetained<IOSurfaceRef>,
    texture: Retained<ProtocolObject<dyn MTLTexture>>,
    width: u32,
    height: u32,
}

impl SurfaceTarget {
    pub const FORMAT: MTLPixelFormat = MTLPixelFormat::BGRA8Unorm;

    pub fn new(gpu: &Gpu, width: u32, height: u32) -> Result<Self, Error> {
        let surface = bgra_surface(width, height).ok_or(Error::Allocation("a surface"))?;

        // SAFETY: the format is a plain 8-bit color format and the size is a valid 2D extent.
        let descriptor = unsafe {
            MTLTextureDescriptor::texture2DDescriptorWithPixelFormat_width_height_mipmapped(
                Self::FORMAT,
                width as usize,
                height as usize,
                false,
            )
        };
        descriptor.setUsage(MTLTextureUsage::RenderTarget);
        let texture = gpu
            .device
            .newTextureWithDescriptor_iosurface_plane(&descriptor, &surface, 0)
            .ok_or(Error::Allocation("a surface texture"))?;
        Ok(Self {
            surface,
            texture,
            width,
            height,
        })
    }

    /// Draws the synced scene and returns its RGBA pixels, top to bottom, and the number of draw
    /// calls.
    pub fn screenshot(&self, gpu: &Gpu, quads: &mut QuadRenderer, clear: Rgba) -> (Vec<u8>, u32) {
        autoreleasepool(|_| {
            let Some(commands) = gpu.queue.commandBuffer() else {
                return (Vec::new(), 0);
            };
            let draw_calls = quads.encode(&commands, &self.texture, clear);
            commands.commit();
            commands.waitUntilCompleted();
            (self.read_pixels(), draw_calls)
        })
    }

    fn read_pixels(&self) -> Vec<u8> {
        let (width, height) = (self.width as usize, self.height as usize);
        let options = IOSurfaceLockOptions::ReadOnly;
        // SAFETY: a null seed is allowed.
        if unsafe { self.surface.lock(options, std::ptr::null_mut()) } != 0 {
            return Vec::new();
        }
        let stride = self.surface.bytes_per_row();
        let base: NonNull<u8> = self.surface.base_address().cast();
        let mut pixels = Vec::with_capacity(width * height * 4);
        for row in 0..height {
            // SAFETY: the locked surface has `height` rows of `stride` bytes, `width` texels each.
            let line =
                unsafe { std::slice::from_raw_parts(base.as_ptr().add(row * stride), width * 4) };
            for texel in line.chunks_exact(4) {
                pixels.extend_from_slice(&[texel[2], texel[1], texel[0], texel[3]]);
            }
        }
        // SAFETY: the surface was locked above with these same options.
        unsafe { self.surface.unlock(options, std::ptr::null_mut()) };
        pixels
    }
}

struct WindowSurface {
    target: SurfaceTarget,
    drawn_by: Option<Commands>,
}

impl WindowSurface {
    fn is_free(&self) -> bool {
        self.drawn_by.as_ref().is_none_or(is_done) && !self.target.surface.is_in_use()
    }
}

struct Pending {
    surface: usize,
    commands: Option<Commands>,
}

/// Presents frames by swapping the `contents` of a `CALayer`, without `CAMetalLayer` (ADR-0009).
pub struct SurfaceBackend {
    gpu: Gpu,
    quads: QuadRenderer,
    host: Retained<CALayer>,
    layer: Retained<CALayer>,
    surfaces: Vec<WindowSurface>,
    size: (u32, u32),
    shown: Option<usize>,
    pending: Option<Pending>,
    cover: Option<Retained<CALayer>>,
}

impl SurfaceBackend {
    /// Creates the backend; the caller must pace the frames, since nothing here waits for vsync.
    pub fn new(window: RawWindowHandle, width: u32, height: u32) -> Result<Self, Error> {
        let host = host_layer(window)?;
        Self::attach(Self::prepare()?, &host, None, width, height)
    }

    pub(crate) fn prepare() -> Result<(Gpu, Pipelines), Error> {
        let gpu = Gpu::new()?;
        let pipelines = Pipelines::new(&gpu, SurfaceTarget::FORMAT)?;
        pipelines.warm_up(&gpu, SurfaceTarget::FORMAT)?;
        Ok((gpu, pipelines))
    }

    pub(crate) fn attach(
        (gpu, pipelines): (Gpu, Pipelines),
        host: &CALayer,
        above: Option<&CALayer>,
        width: u32,
        height: u32,
    ) -> Result<Self, Error> {
        let quads = QuadRenderer::with_pipelines(&gpu, pipelines)?;
        let layer = CALayer::new();
        layer.setOpaque(true);
        match above {
            Some(sibling) => host.insertSublayer_below(&layer, Some(sibling)),
            None => host.addSublayer(&layer),
        }
        let mut backend = Self {
            gpu,
            quads,
            host: host.retain(),
            layer,
            surfaces: Vec::new(),
            size: (0, 0),
            shown: None,
            pending: None,
            cover: None,
        };
        backend.resize(width, height);
        Ok(backend)
    }

    pub(crate) fn hide_on_present(&mut self, cover: &CALayer) {
        self.cover = Some(cover.retain());
    }

    pub(crate) fn cancel(&mut self) {
        self.pending = None;
    }
}

impl Drop for SurfaceBackend {
    fn drop(&mut self) {
        self.layer.removeFromSuperlayer();
    }
}

impl WindowRenderer for SurfaceBackend {
    fn resize(&mut self, width: u32, height: u32) {
        if width == 0 || height == 0 || (width, height) == self.size {
            return;
        }
        self.size = (width, height);
        self.shown = None;
        self.pending = None;
        self.surfaces.clear();
        CATransaction::begin();
        CATransaction::setDisableActions(true);
        self.layer.setFrame(self.host.bounds());
        CATransaction::commit();
    }

    fn size(&self) -> (u32, u32) {
        self.size
    }

    fn begin_frame(&mut self) -> FrameStart {
        let free = (0..self.surfaces.len())
            .find(|&index| self.shown != Some(index) && self.surfaces[index].is_free());
        let surface = match free {
            Some(surface) => surface,
            None if self.surfaces.len() == MAX_SURFACES => return FrameStart::Retry,
            None => {
                let (width, height) = self.size;
                let Ok(target) = SurfaceTarget::new(&self.gpu, width, height) else {
                    return FrameStart::Skip;
                };
                self.surfaces.push(WindowSurface {
                    target,
                    drawn_by: None,
                });
                self.surfaces.len() - 1
            }
        };
        self.pending = Some(Pending {
            surface,
            commands: None,
        });
        FrameStart::Ready
    }

    fn sync(&mut self, scene: &mut Scene, scale: f32) -> SyncStats {
        let (width, height) = self.size;
        let viewport = Viewport {
            width,
            height,
            scale,
        };
        self.quads.sync(scene, viewport)
    }

    fn enter_idle(&mut self) -> bool {
        if let Some(shown) = &mut self.shown {
            self.surfaces.swap(0, std::mem::take(shown));
            self.surfaces.truncate(1);
        }
        false
    }

    fn free_memory(&mut self) {
        self.quads.release();
    }

    fn render(&mut self, clear: Rgba) -> u32 {
        let Some(pending) = &mut self.pending else {
            return 0;
        };
        let Some(commands) = self.gpu.queue.commandBuffer() else {
            return 0;
        };
        let target = &self.surfaces[pending.surface].target;
        let draw_calls = self.quads.encode(&commands, &target.texture, clear);
        pending.commands = Some(commands);
        draw_calls
    }

    fn present(&mut self) {
        let Some(pending) = self.pending.take() else {
            return;
        };
        let Some(commands) = pending.commands else {
            return;
        };
        let layer = self.layer.clone();
        let drawn = &mut self.surfaces[pending.surface];
        let surface = drawn.target.surface.clone();
        let cover = self.cover.take();
        let show = RcBlock::new(move |_: NonNull<ProtocolObject<dyn MTLCommandBuffer>>| {
            let contents: &CFType = &surface;
            CATransaction::begin();
            CATransaction::setDisableActions(true);
            // SAFETY: an `IOSurface` is one of the object types a layer accepts as its contents.
            unsafe { layer.setContents(Some(contents.as_ref())) };
            if let Some(cover) = &cover {
                cover.setHidden(true);
            }
            CATransaction::commit();
        });
        // SAFETY: the block only runs one transaction, allowed on any thread, and keeps its objects
        // alive.
        unsafe { commands.addScheduledHandler(RcBlock::as_ptr(&show)) };
        commands.commit();
        drawn.drawn_by = Some(commands);
        self.shown = Some(pending.surface);
    }
}

#[cfg(test)]
mod tests {
    use aratu_scene::{QuadStyle, Rect};
    use objc2_metal::MTLSharedEvent;

    use super::*;

    fn draw(backend: &mut SurfaceBackend, scene: &mut Scene) -> FrameStart {
        let start = backend.begin_frame();
        if start == FrameStart::Ready {
            backend.sync(scene, 1.0);
            backend.render(Rgba::WHITE);
            backend.present();
        }
        start
    }

    #[test]
    fn a_frame_waits_while_the_gpu_is_behind_on_every_surface() {
        let Ok(prepared) = SurfaceBackend::prepare() else {
            return;
        };
        let host = CALayer::new();
        let mut backend = SurfaceBackend::attach(prepared, &host, None, 64, 64).expect("a layer");
        let mut scene = Scene::new();
        let layer = scene.push_layer();
        let square = Rect::new(0.0, 0.0, 8.0, 8.0);
        scene[layer]
            .quads
            .insert(square, QuadStyle::fill(Rgba::BLACK));
        let gate = backend.gpu.device.newSharedEvent().expect("an event");
        let blocked = backend.gpu.queue.commandBuffer().expect("commands");
        blocked.encodeWaitForEvent_value(ProtocolObject::from_ref(&*gate), 1);
        blocked.commit();

        for frame in 0..MAX_SURFACES {
            let start = draw(&mut backend, &mut scene);
            assert_eq!(start, FrameStart::Ready, "frame {frame}");
        }
        assert_eq!(draw(&mut backend, &mut scene), FrameStart::Retry);

        gate.setSignaledValue(1);
        let last = backend.gpu.queue.commandBuffer().expect("commands");
        last.commit();
        last.waitUntilCompleted();
        assert_eq!(draw(&mut backend, &mut scene), FrameStart::Ready);
    }
}
