use aratu_render::{FrameStart, SyncStats, Viewport, WindowRenderer};
use aratu_scene::{Rgba, Scene};
use objc2::rc::Retained;
use objc2::runtime::ProtocolObject;
use objc2_core_foundation::CGSize;
use objc2_metal::{MTLCommandBuffer, MTLCommandQueue, MTLDrawable, MTLPixelFormat};
use objc2_quartz_core::{CAMetalDrawable, CAMetalLayer};
use raw_window_handle::RawWindowHandle;

use crate::gpu::{Error, Gpu};
use crate::quads::QuadRenderer;

const FORMAT: MTLPixelFormat = MTLPixelFormat::BGRA8Unorm;
const DRAWABLES: usize = 2;

struct Pending {
    drawable: Retained<ProtocolObject<dyn CAMetalDrawable>>,
    commands: Option<Retained<ProtocolObject<dyn MTLCommandBuffer>>>,
}

pub struct WindowBackend {
    gpu: Gpu,
    quads: QuadRenderer,
    layer: Retained<CAMetalLayer>,
    _attachment: raw_window_metal::Layer,
    size: (u32, u32),
    pending: Option<Pending>,
}

impl WindowBackend {
    pub fn new(window: RawWindowHandle, width: u32, height: u32) -> Result<Self, Error> {
        let attachment = match window {
            // SAFETY: winit hands out the handle on the main thread, and the view it names
            // stays alive for as long as the window that owns this backend.
            RawWindowHandle::AppKit(handle) => unsafe {
                raw_window_metal::Layer::from_ns_view(handle.ns_view)
            },
            // SAFETY: as above, for the UIKit view.
            RawWindowHandle::UiKit(handle) => unsafe {
                raw_window_metal::Layer::from_ui_view(handle.ui_view)
            },
            _ => return Err(Error::UnsupportedWindow),
        };
        // SAFETY: `raw-window-metal` documents the pointer as a valid `CAMetalLayer`, and
        // retaining it here keeps it valid independently of `attachment`.
        let layer =
            unsafe { Retained::retain(attachment.as_ptr().cast::<CAMetalLayer>().as_ptr()) }
                .ok_or(Error::Allocation("a Metal layer"))?;

        let gpu = Gpu::new()?;
        let quads = QuadRenderer::new(&gpu, FORMAT)?;

        layer.setDevice(Some(&gpu.device));
        layer.setPixelFormat(FORMAT);
        layer.setFramebufferOnly(true);
        layer.setMaximumDrawableCount(DRAWABLES);
        let mut backend = Self {
            gpu,
            quads,
            layer,
            _attachment: attachment,
            size: (0, 0),
            pending: None,
        };
        backend.resize(width, height);
        Ok(backend)
    }
}

impl WindowRenderer for WindowBackend {
    fn resize(&mut self, width: u32, height: u32) {
        if width == 0 || height == 0 || (width, height) == self.size {
            return;
        }
        self.size = (width, height);
        self.layer.setDrawableSize(CGSize {
            width: f64::from(width),
            height: f64::from(height),
        });
    }

    fn size(&self) -> (u32, u32) {
        self.size
    }

    fn begin(&mut self) -> FrameStart {
        match self.layer.nextDrawable() {
            Some(drawable) => {
                self.pending = Some(Pending {
                    drawable,
                    commands: None,
                });
                FrameStart::Ready
            }
            None => FrameStart::Skip,
        }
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

    fn release(&mut self) {
        self.quads.release();
    }

    fn render(&mut self, clear: Rgba) -> u32 {
        let Some(pending) = &mut self.pending else {
            return 0;
        };
        let Some(commands) = self.gpu.queue.commandBuffer() else {
            return 0;
        };
        let draw_calls = self
            .quads
            .encode(&commands, &pending.drawable.texture(), clear);
        pending.commands = Some(commands);
        draw_calls
    }

    fn present(&mut self) {
        let Some(pending) = self.pending.take() else {
            return;
        };
        if let Some(commands) = pending.commands {
            let drawable: &ProtocolObject<dyn MTLDrawable> =
                ProtocolObject::from_ref(&*pending.drawable);
            commands.presentDrawable(drawable);
            commands.commit();
        }
    }
}
