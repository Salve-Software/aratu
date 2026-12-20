use aratu_render::{FrameStart, SyncStats, Viewport, WindowRenderer};
use aratu_scene::{Rgba, Scene};

use crate::{Acquired, Error, Frame, Gpu, QuadRenderer, RenderSurface};

pub struct WindowBackend {
    gpu: Gpu,
    surface: RenderSurface,
    quads: QuadRenderer,
    frame: Option<Frame>,
}

impl WindowBackend {
    pub fn new(
        target: impl Into<wgpu::SurfaceTarget<'static>>,
        width: u32,
        height: u32,
    ) -> Result<Self, Error> {
        let (gpu, surface) = Gpu::with_surface(target, width, height)?;
        let quads = QuadRenderer::new(&gpu, surface.format());
        Ok(Self {
            gpu,
            surface,
            quads,
            frame: None,
        })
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
