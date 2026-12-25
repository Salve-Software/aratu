//! Runs the conformance tests on the wgpu backend.

use aratu_render::conformance::{Screenshot, TestBackend};
use aratu_render::{SyncStats, Viewport, conformance_tests};
use aratu_scene::{Rgba, Scene};
use aratu_wgpu::{Gpu, OFFSCREEN_FORMAT, Offscreen, QuadRenderer};

struct WgpuStage {
    gpu: Gpu,
    renderer: QuadRenderer,
    target: Offscreen,
    viewport: Viewport,
}

impl TestBackend for WgpuStage {
    fn open(width: u32, height: u32, scale: f32) -> Option<Self> {
        let gpu = match Gpu::headless() {
            Ok(gpu) => gpu,
            Err(error) => {
                eprintln!("skipping GPU test: {error}");
                return None;
            }
        };
        let renderer = QuadRenderer::new(&gpu, OFFSCREEN_FORMAT);
        let target = Offscreen::new(&gpu, width, height);
        let viewport = Viewport {
            width,
            height,
            scale,
        };
        Some(Self {
            gpu,
            renderer,
            target,
            viewport,
        })
    }

    fn sync(&mut self, scene: &mut Scene) -> SyncStats {
        let stats = self.renderer.sync(scene, self.viewport);
        self.screenshot(Rgba::TRANSPARENT);
        stats
    }

    fn screenshot(&mut self, clear: Rgba) -> Screenshot {
        let draw_calls = self.renderer.render(self.target.view(), clear);
        Screenshot {
            pixels: self.target.read(&self.gpu),
            width: self.viewport.width,
            draw_calls,
        }
    }

    fn set_hole(&mut self, view: u32, open: bool) {
        self.renderer.set_hole(view, open);
    }
}

conformance_tests!(WgpuStage);
conformance_tests!(glyphs WgpuStage);
conformance_tests!(images WgpuStage);
conformance_tests!(clips WgpuStage);
conformance_tests!(masks WgpuStage);
conformance_tests!(uneven WgpuStage);
conformance_tests!(looks WgpuStage);
conformance_tests!(holes WgpuStage);
