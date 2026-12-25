//! The conformance tests.

use std::time::Instant;

use aratu_render::conformance::{Screenshot, TestBackend};
use aratu_render::{ChangeTracker, SceneChanges, SyncStats, Viewport, conformance_tests};
use aratu_scene::{Rgba, Scene};
use aratu_surfaces::SurfaceTree;

use crate::screen::Screen;

struct SurfaceStage {
    tree: SurfaceTree<Screen>,
    tracker: ChangeTracker,
    message: SceneChanges,
    viewport: Viewport,
}

impl TestBackend for SurfaceStage {
    const COUNTS_UPLOADS: bool = false;

    fn open(width: u32, height: u32, scale: f32) -> Option<Self> {
        Some(Self {
            tree: SurfaceTree::new(Screen::default()),
            tracker: ChangeTracker::default(),
            message: SceneChanges::default(),
            viewport: Viewport {
                width,
                height,
                scale,
            },
        })
    }

    fn sync(&mut self, scene: &mut Scene) -> SyncStats {
        let (viewport, now) = (self.viewport, Instant::now());
        let stats = (self.tracker).collect(scene, viewport, now, &mut self.message);
        self.screenshot(Rgba::TRANSPARENT);
        stats
    }

    fn screenshot(&mut self, clear: Rgba) -> Screenshot {
        (self.tree)
            .render(&mut self.message, clear, Instant::now())
            .unwrap();
        let Viewport { width, height, .. } = self.viewport;
        while self.tree.prepare().unwrap() {}
        Screenshot {
            pixels: self.tree.compositor().picture([width, height]),
            width,
            draw_calls: 0,
        }
    }
}

conformance_tests!(SurfaceStage);
conformance_tests!(glyphs SurfaceStage);
conformance_tests!(images SurfaceStage);
conformance_tests!(clips SurfaceStage);
conformance_tests!(masks SurfaceStage);
conformance_tests!(uneven SurfaceStage);
