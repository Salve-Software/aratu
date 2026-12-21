//! Runs the conformance tests on the Metal backend, on the real GPU.
#![cfg(target_vendor = "apple")]

use aratu_metal::{Gpu, Offscreen, QuadRenderer, SurfaceTarget};
use aratu_render::conformance::{Shot, Stage};
use aratu_render::{SyncStats, Viewport, conformance_tests};
use aratu_scene::{Rgba, Scene};

struct MetalStage {
    gpu: Gpu,
    renderer: QuadRenderer,
    target: Offscreen,
    viewport: Viewport,
}

impl Stage for MetalStage {
    fn open(width: u32, height: u32, scale: f32) -> Option<Self> {
        let gpu = match Gpu::new() {
            Ok(gpu) => gpu,
            Err(error) => {
                eprintln!("skipping GPU test: {error}");
                return None;
            }
        };
        let renderer = QuadRenderer::new(&gpu, Offscreen::FORMAT).expect("the quad pipeline");
        let target = Offscreen::new(&gpu, width, height).expect("the offscreen target");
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
        self.renderer
            .sync(&self.gpu, scene, self.viewport)
            .expect("the scene's buffers")
    }

    fn shoot(&mut self, clear: Rgba) -> Shot {
        let (pixels, draw_calls) = self.target.shoot(&self.gpu, &mut self.renderer, clear);
        Shot {
            pixels,
            width: self.viewport.width,
            draw_calls,
        }
    }
}

conformance_tests!(MetalStage);
conformance_tests!(glyphs MetalStage);
conformance_tests!(images MetalStage);

mod surface {
    use super::*;

    struct SurfaceStage {
        gpu: Gpu,
        renderer: QuadRenderer,
        target: SurfaceTarget,
        viewport: Viewport,
    }

    impl Stage for SurfaceStage {
        fn open(width: u32, height: u32, scale: f32) -> Option<Self> {
            let gpu = match Gpu::new() {
                Ok(gpu) => gpu,
                Err(error) => {
                    eprintln!("skipping GPU test: {error}");
                    return None;
                }
            };
            let renderer =
                QuadRenderer::new(&gpu, SurfaceTarget::FORMAT).expect("the quad pipeline");
            let target = SurfaceTarget::new(&gpu, width, height).expect("the surface target");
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
            self.renderer
                .sync(&self.gpu, scene, self.viewport)
                .expect("the scene's buffers")
        }

        fn shoot(&mut self, clear: Rgba) -> Shot {
            let (pixels, draw_calls) = self.target.shoot(&self.gpu, &mut self.renderer, clear);
            Shot {
                pixels,
                width: self.viewport.width,
                draw_calls,
            }
        }
    }

    conformance_tests!(SurfaceStage);
    conformance_tests!(glyphs SurfaceStage);
    conformance_tests!(images SurfaceStage);
}

#[cfg(target_os = "macos")]
mod layers {
    use aratu_metal::{LayerOffscreen, LayerTree};

    use super::*;

    struct LayerStage {
        tree: LayerTree,
        target: LayerOffscreen,
        width: u32,
    }

    impl Stage for LayerStage {
        const COUNTS_UPLOADS: bool = false;

        fn open(width: u32, height: u32, scale: f32) -> Option<Self> {
            let tree = LayerTree::new();
            match LayerOffscreen::new(&tree, width, height, scale) {
                Ok(target) => Some(Self {
                    tree,
                    target,
                    width,
                }),
                Err(error) => {
                    eprintln!("skipping compositor test: {error}");
                    None
                }
            }
        }

        fn sync(&mut self, scene: &mut Scene) -> SyncStats {
            self.tree.sync(scene)
        }

        fn shoot(&mut self, clear: Rgba) -> Shot {
            Shot {
                pixels: self.target.shoot(&mut self.tree, clear),
                width: self.width,
                draw_calls: 0,
            }
        }
    }

    conformance_tests!(LayerStage);
    conformance_tests!(glyphs LayerStage);
    conformance_tests!(images LayerStage);
}
