//! Runs the conformance tests on the processor.

use aratu_raster::{Bitmap, Raster};
use aratu_render::conformance::{Screenshot, TestBackend};
use aratu_render::{SyncStats, Viewport, conformance_tests};
use aratu_scene::{Rgba, Scene};

struct RasterStage {
    raster: Raster,
    target: Bitmap,
    viewport: Viewport,
}

impl TestBackend for RasterStage {
    const COUNTS_UPLOADS: bool = false;

    fn open(width: u32, height: u32, scale: f32) -> Option<Self> {
        Some(Self {
            raster: Raster::default(),
            target: Bitmap::new(width, height),
            viewport: Viewport {
                width,
                height,
                scale,
            },
        })
    }

    fn sync(&mut self, scene: &mut Scene) -> SyncStats {
        self.raster.sync(scene, self.viewport);
        SyncStats::default()
    }

    fn screenshot(&mut self, clear: Rgba) -> Screenshot {
        self.raster.draw(&mut self.target, clear);
        Screenshot {
            pixels: self.target.as_bytes().to_vec(),
            width: self.viewport.width,
            draw_calls: 0,
        }
    }

    fn set_hole(&mut self, view: u32, open: bool) {
        self.raster.set_hole(view, open);
    }
}

conformance_tests!(RasterStage);
conformance_tests!(glyphs RasterStage);
conformance_tests!(images RasterStage);
conformance_tests!(clips RasterStage);
conformance_tests!(masks RasterStage);
conformance_tests!(uneven RasterStage);
conformance_tests!(holes RasterStage);
