use aratu_render::{FrameStart, SyncStats, Viewport, WindowRenderer};
use aratu_scene::{Rgba, Scene};

use crate::{Acquired, Error, Frame, Gpu, QuadRenderer, RenderSurface};

/// The format of nearly every window, for pipelines made before there is one.
const LIKELY: wgpu::TextureFormat = match cfg!(target_os = "android") {
    true => wgpu::TextureFormat::Rgba8Unorm,
    false => wgpu::TextureFormat::Bgra8Unorm,
};

/// All that drawing in a window takes but the window: made ahead of it, or kept from the last.
pub struct Prepared {
    gpu: Gpu,
    quads: QuadRenderer,
    format: wgpu::TextureFormat,
}

impl Prepared {
    /// What `WindowBackend::split` gave, without the surface, whose format this is.
    pub fn from_parts(gpu: Gpu, quads: QuadRenderer, format: wgpu::TextureFormat) -> Self {
        Self { gpu, quads, format }
    }

    /// Opens the GPU and makes the pipelines; it is slow, and any thread may do it.
    pub fn new() -> Result<Self, Error> {
        let gpu = Gpu::headless()?;
        Ok(Self {
            quads: QuadRenderer::new(&gpu, LIKELY),
            gpu,
            format: LIKELY,
        })
    }
}

pub struct WindowBackend {
    frame: Option<Frame>,
    surface: RenderSurface,
    quads: QuadRenderer,
    gpu: Gpu,
}

impl WindowBackend {
    pub fn new(
        target: impl Into<wgpu::SurfaceTarget<'static>> + Clone,
        width: u32,
        height: u32,
    ) -> Result<Self, Error> {
        let attached = Self::attach(Prepared::new()?, target.clone(), width, height);
        attached.or_else(|_| {
            let (gpu, surface) = Gpu::with_surface(target, width, height)?;
            Ok(Self {
                quads: QuadRenderer::new(&gpu, surface.format()),
                frame: None,
                surface,
                gpu,
            })
        })
    }

    /// Shows in a window with what was prepared; an error when that GPU cannot, or is gone.
    pub fn attach(
        prepared: Prepared,
        target: impl Into<wgpu::SurfaceTarget<'static>>,
        width: u32,
        height: u32,
    ) -> Result<Self, Error> {
        let Prepared { gpu, quads, format } = prepared;
        if gpu.is_lost() {
            return Err(Error::Lost);
        }
        let surface = RenderSurface::create(&gpu, target, width, height)?;
        let quads = match surface.format() == format {
            true => quads,
            false => QuadRenderer::new(&gpu, surface.format()),
        };
        Ok(Self {
            frame: None,
            surface,
            quads,
            gpu,
        })
    }

    /// The pieces, for a shell that draws on a thread of its own.
    pub fn split(self) -> (Gpu, QuadRenderer, RenderSurface) {
        (self.gpu, self.quads, self.surface)
    }
}

impl WindowRenderer for WindowBackend {
    fn resize(&mut self, width: u32, height: u32) {
        self.surface.resize(&self.gpu, width, height);
    }

    fn size(&self) -> (u32, u32) {
        self.surface.size()
    }

    fn begin(&mut self) -> FrameStart {
        match self.surface.acquire(&self.gpu) {
            Acquired::Frame(frame) => {
                self.frame = Some(frame);
                FrameStart::Ready
            }
            Acquired::Retry => FrameStart::Retry,
            Acquired::Skip => FrameStart::Skip,
        }
    }

    fn sync(&mut self, scene: &mut Scene, scale: f32) -> SyncStats {
        let (width, height) = self.surface.size();
        let viewport = Viewport {
            width,
            height,
            scale,
        };
        self.quads.sync(&self.gpu, scene, viewport)
    }

    fn render(&mut self, clear: Rgba) -> u32 {
        match &self.frame {
            Some(frame) => self.quads.render(&self.gpu, &frame.view, clear),
            None => 0,
        }
    }

    fn present(&mut self) {
        if let Some(frame) = self.frame.take() {
            frame.present(&self.gpu);
        }
    }
}
