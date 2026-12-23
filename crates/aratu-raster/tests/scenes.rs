//! Runs the conformance tests on the processor.

use std::cell::RefCell;

use aratu_raster::{Bitmap, Raster};
use aratu_render::conformance::{Screenshot, TestBackend};
use aratu_render::{SceneRenderer, SyncStats, Viewport, conformance_tests};
use aratu_scene::{Rgba, Scene};

struct RasterStage {
    renderer: SceneRenderer<Raster<Bitmap>>,
    target: RefCell<Bitmap>,
    viewport: Viewport,
}

impl TestBackend for RasterStage {
    fn open(width: u32, height: u32, scale: f32) -> Option<Self> {
        Some(Self {
            renderer: SceneRenderer::new(Raster::default()),
            target: RefCell::new(Bitmap::new(width, height)),
            viewport: Viewport {
                width,
                height,
                scale,
            },
        })
    }

    fn sync(&mut self, scene: &mut Scene) -> SyncStats {
        let stats = self.renderer.sync(scene, self.viewport);
        self.screenshot(Rgba::TRANSPARENT);
        stats
    }

    fn screenshot(&mut self, clear: Rgba) -> Screenshot {
        let Ok(draw_calls) = self.renderer.draw(&self.target, clear);
        Screenshot {
            pixels: self.target.borrow().as_bytes().to_vec(),
            width: self.viewport.width,
            draw_calls,
        }
    }

    fn set_hole(&mut self, view: u32, open: bool) {
        self.renderer.set_hole(view, open);
    }
}

conformance_tests!(RasterStage);
conformance_tests!(glyphs RasterStage);
conformance_tests!(images RasterStage);
conformance_tests!(looks RasterStage);
conformance_tests!(holes RasterStage);
