use std::ptr::NonNull;

use aratu_render::{FrameStart, SyncStats, Viewport, WindowRenderer};
use aratu_scene::{Rgba, Scene};
use block2::RcBlock;
use objc2::msg_send;
use objc2::rc::{Retained, autoreleasepool};
use objc2::runtime::{AnyObject, ProtocolObject};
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

use crate::gpu::{Error, Gpu};
use crate::quads::QuadRenderer;

const BGRA: i32 = i32::from_be_bytes(*b"BGRA");
const SURFACES: usize = 3;
const MOST_SURFACES: usize = 6;

/// Uma superfície que o compositor do sistema sabe mostrar, e a textura que desenha nela.
pub struct SurfaceTarget {
    surface: CFRetained<IOSurfaceRef>,
    texture: Retained<ProtocolObject<dyn MTLTexture>>,
    width: u32,
    height: u32,
}

impl SurfaceTarget {
    pub const FORMAT: MTLPixelFormat = MTLPixelFormat::BGRA8Unorm;

    pub fn new(gpu: &Gpu, width: u32, height: u32) -> Result<Self, Error> {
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
        let surface = unsafe { IOSurfaceRef::new(properties.as_opaque()) }
            .ok_or(Error::Allocation("a surface"))?;
        // SAFETY: CoreGraphics exports the name as an immutable string constant.
        let srgb = CGColorSpace::with_name(Some(unsafe { kCGColorSpaceSRGB }));
        if let Some(profile) = srgb.and_then(|space| space.property_list()) {
            // SAFETY: this key takes the property list of a color space, which `profile` is.
            unsafe { surface.set_value(kIOSurfaceColorSpace, &profile) };
        }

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

    /// Desenha a cena já sincronizada e devolve as linhas RGBA, de cima para baixo, e os draw calls.
    pub fn shoot(&self, gpu: &Gpu, quads: &QuadRenderer, clear: Rgba) -> (Vec<u8>, u32) {
        autoreleasepool(|_| {
            let Some(commands) = gpu.queue.commandBuffer() else {
                return (Vec::new(), 0);
            };
            let draw_calls = quads.encode(&commands, &self.texture, clear);
            commands.commit();
            commands.waitUntilCompleted();
            (self.read(), draw_calls)
        })
    }

    fn read(&self) -> Vec<u8> {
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
            // SAFETY: while locked, the surface maps `height` rows of `stride` bytes at `base`,
            // and a row of four-byte texels is at least `width * 4` bytes long.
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

struct Pending {
    target: usize,
    commands: Option<Retained<ProtocolObject<dyn MTLCommandBuffer>>>,
}

/// Apresenta trocando o `contents` de uma `CALayer` comum, sem `CAMetalLayer` (ADR-0009).
pub struct SurfaceBackend {
    gpu: Gpu,
    quads: QuadRenderer,
    host: Retained<CALayer>,
    layer: Retained<CALayer>,
    targets: Vec<SurfaceTarget>,
    size: (u32, u32),
    shown: Option<usize>,
    pending: Option<Pending>,
}

impl SurfaceBackend {
    /// Quem chama precisa dar o compasso dos frames: nada aqui espera pelo vsync.
    pub fn new(window: RawWindowHandle, width: u32, height: u32) -> Result<Self, Error> {
        let host: Option<Retained<CALayer>> = match window {
            RawWindowHandle::AppKit(handle) => {
                // SAFETY: the handle names the window's `NSView`, which winit keeps alive for
                // as long as the window exists.
                let view: &AnyObject = unsafe { handle.ns_view.cast().as_ref() };
                // SAFETY: `NSView` has both methods; `layer` returns a `CALayer` or nil.
                unsafe {
                    let _: () = msg_send![view, setWantsLayer: true];
                    msg_send![view, layer]
                }
            }
            RawWindowHandle::UiKit(handle) => {
                // SAFETY: as above, for the `UIView`, whose `layer` is never nil.
                let view: &AnyObject = unsafe { handle.ui_view.cast().as_ref() };
                // SAFETY: `UIView` has `layer`, which returns a `CALayer`.
                unsafe { msg_send![view, layer] }
            }
            _ => return Err(Error::UnsupportedWindow),
        };
        let host = host.ok_or(Error::UnsupportedWindow)?;
        let layer = CALayer::new();
        layer.setOpaque(true);
        host.addSublayer(&layer);

        let gpu = Gpu::new()?;
        let quads = QuadRenderer::new(&gpu, SurfaceTarget::FORMAT)?;
        let mut backend = Self {
            gpu,
            quads,
            host,
            layer,
            targets: Vec::new(),
            size: (0, 0),
            shown: None,
            pending: None,
        };
        backend.resize(width, height);
        Ok(backend)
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
        self.targets = (0..SURFACES)
            .map_while(|_| SurfaceTarget::new(&self.gpu, width, height).ok())
            .collect();
        CATransaction::begin();
        CATransaction::setDisableActions(true);
        self.layer.setFrame(self.host.bounds());
        CATransaction::commit();
    }

    fn size(&self) -> (u32, u32) {
        self.size
    }

    fn begin(&mut self) -> FrameStart {
        if self.targets.is_empty() {
            return FrameStart::Skip;
        }
        let free = (0..self.targets.len())
            .find(|&index| self.shown != Some(index) && !self.targets[index].surface.is_in_use());
        let target = match free {
            Some(target) => target,
            None if self.targets.len() < MOST_SURFACES => {
                let (width, height) = self.size;
                match SurfaceTarget::new(&self.gpu, width, height) {
                    Ok(target) => self.targets.push(target),
                    Err(_) => return FrameStart::Retry,
                }
                self.targets.len() - 1
            }
            None => return FrameStart::Retry,
        };
        self.pending = Some(Pending {
            target,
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
        self.quads
            .sync(&self.gpu, scene, viewport)
            .expect("Metal ran out of memory for the scene's buffers")
    }

    fn render(&mut self, clear: Rgba) -> u32 {
        let Some(pending) = &mut self.pending else {
            return 0;
        };
        let Some(commands) = self.gpu.queue.commandBuffer() else {
            return 0;
        };
        let target = &self.targets[pending.target];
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
        let surface = self.targets[pending.target].surface.clone();
        let show = RcBlock::new(move |_: NonNull<ProtocolObject<dyn MTLCommandBuffer>>| {
            let contents: &CFType = &surface;
            CATransaction::begin();
            CATransaction::setDisableActions(true);
            // SAFETY: an `IOSurface` is one of the object types a layer accepts as its contents.
            unsafe { layer.setContents(Some(contents.as_ref())) };
            CATransaction::commit();
        });
        // SAFETY: the block has the handler's signature, and Metal copies it. It runs on a
        // Metal thread once the GPU has the commands, which is when the compositor may read
        // the surface; all it does there is one explicit transaction, which Core Animation
        // accepts from any thread, on a layer and a surface that it keeps alive.
        unsafe { commands.addScheduledHandler(RcBlock::as_ptr(&show)) };
        commands.commit();
        self.shown = Some(pending.target);
    }
}
