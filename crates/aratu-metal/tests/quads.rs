//! Runs the conformance tests on the Metal and Core Animation backends.
#![cfg(target_vendor = "apple")]

use aratu_metal::{Gpu, Offscreen, QuadRenderer, SurfaceTarget, share_image};
use aratu_render::conformance::{Screenshot, TestBackend};
use aratu_render::{SyncStats, Viewport, conformance_tests};
use aratu_scene::{Image, Rgba, Scene};

struct MetalStage {
    gpu: Gpu,
    renderer: QuadRenderer,
    target: Offscreen,
    viewport: Viewport,
}

impl TestBackend for MetalStage {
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

    fn place(image: Image) -> Image {
        share_image(image)
    }

    fn sync(&mut self, scene: &mut Scene) -> SyncStats {
        let stats = self.renderer.sync(scene, self.viewport);
        self.screenshot(Rgba::TRANSPARENT);
        stats
    }

    fn screenshot(&mut self, clear: Rgba) -> Screenshot {
        let (pixels, draw_calls) = self.target.screenshot(&self.gpu, &mut self.renderer, clear);
        Screenshot {
            pixels,
            width: self.viewport.width,
            draw_calls,
        }
    }

    fn set_hole(&mut self, view: u32, open: bool) {
        self.renderer.set_hole(view, open);
    }
}

conformance_tests!(MetalStage);
conformance_tests!(glyphs MetalStage);
conformance_tests!(images MetalStage);
conformance_tests!(clips MetalStage);
conformance_tests!(masks MetalStage);
conformance_tests!(uneven MetalStage);
conformance_tests!(looks MetalStage);
conformance_tests!(holes MetalStage);

mod surface {
    use super::*;

    struct SurfaceStage {
        gpu: Gpu,
        renderer: QuadRenderer,
        target: SurfaceTarget,
        viewport: Viewport,
    }

    impl TestBackend for SurfaceStage {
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

        fn place(image: Image) -> Image {
            share_image(image)
        }

        fn sync(&mut self, scene: &mut Scene) -> SyncStats {
            let stats = self.renderer.sync(scene, self.viewport);
            self.screenshot(Rgba::TRANSPARENT);
            stats
        }

        fn screenshot(&mut self, clear: Rgba) -> Screenshot {
            let (pixels, draw_calls) = self.target.screenshot(&self.gpu, &mut self.renderer, clear);
            Screenshot {
                pixels,
                width: self.viewport.width,
                draw_calls,
            }
        }
    }

    conformance_tests!(SurfaceStage);
    conformance_tests!(glyphs SurfaceStage);
    conformance_tests!(images SurfaceStage);
    conformance_tests!(clips SurfaceStage);
    conformance_tests!(masks SurfaceStage);
    conformance_tests!(looks SurfaceStage);
}

// Core Animation commits the layers of every thread together, and one that another thread is still
// changing may lose its animations.
#[cfg(target_os = "macos")]
mod turns {
    use std::cell::RefCell;
    use std::rc::{Rc, Weak};
    use std::sync::{Mutex, MutexGuard, PoisonError};

    static TURN: Mutex<()> = Mutex::new(());

    pub(super) type Turn = Rc<MutexGuard<'static, ()>>;

    pub(super) fn wait_for_turn() -> Turn {
        thread_local! {
            static HELD: RefCell<Weak<MutexGuard<'static, ()>>> = const { RefCell::new(Weak::new()) };
        }
        HELD.with_borrow_mut(|held| {
            held.upgrade().unwrap_or_else(|| {
                let turn = Rc::new(TURN.lock().unwrap_or_else(PoisonError::into_inner));
                *held = Rc::downgrade(&turn);
                turn
            })
        })
    }
}

#[cfg(target_os = "macos")]
mod layers {
    use aratu_metal::{LayerOffscreen, LayerTree};

    use super::turns::{Turn, wait_for_turn};
    use super::*;

    struct LayerStage {
        tree: LayerTree,
        target: LayerOffscreen,
        width: u32,
        scale: f32,
        _turn: Turn,
    }

    impl TestBackend for LayerStage {
        const COUNTS_UPLOADS: bool = false;

        fn open(width: u32, height: u32, scale: f32) -> Option<Self> {
            let turn = wait_for_turn();
            let tree = LayerTree::new();
            match LayerOffscreen::new(&tree, width, height, scale) {
                Ok(target) => Some(Self {
                    tree,
                    target,
                    width,
                    scale,
                    _turn: turn,
                }),
                Err(error) => {
                    eprintln!("skipping compositor test: {error}");
                    None
                }
            }
        }

        fn place(image: Image) -> Image {
            share_image(image)
        }

        fn sync(&mut self, scene: &mut Scene) -> SyncStats {
            self.tree.sync(scene, self.scale)
        }

        fn screenshot(&mut self, clear: Rgba) -> Screenshot {
            Screenshot {
                pixels: self.target.screenshot(&mut self.tree, clear),
                width: self.width,
                draw_calls: 0,
            }
        }
    }

    conformance_tests!(LayerStage);
    conformance_tests!(glyphs LayerStage);
    conformance_tests!(images LayerStage);
    conformance_tests!(clips LayerStage);
    conformance_tests!(masks LayerStage);
}

#[cfg(target_os = "macos")]
mod busy_app {
    use std::time::{Duration, Instant};

    use aratu_metal::{LayerOffscreen, LayerTree};
    use aratu_scene::{Placement, QuadStyle, Rect, Rgba, Scene, Track};

    use super::turns::wait_for_turn;

    fn left_edge(pixels: &[u8], width: usize) -> usize {
        let row = &pixels[8 * width * 4..][..width * 4];
        let mut texels = row.chunks_exact(4);
        texels
            .position(|texel| texel == [0, 0, 255, 255])
            .expect("the square is in sight")
    }

    #[test]
    fn the_compositor_moves_a_layer_on_while_the_app_does_nothing() {
        let _turn = wait_for_turn();
        let mut tree = LayerTree::new();
        let Ok(stage) = LayerOffscreen::new(&tree, 400, 16, 1.0) else {
            return;
        };
        let mut scene = Scene::new();
        let layer = scene.push_layer();
        let square = Rect::new(0.0, 0.0, 20.0, 16.0);
        let blue = Rgba::rgb(0, 0, 255);
        scene[layer].quads.insert(square, QuadStyle::fill(blue));
        let mut go = |tree: &mut LayerTree, to: f32, step: Duration| {
            let places = [to - 300.0, to].map(|x| Placement {
                offset: [x, 0.0],
                ..Placement::default()
            });
            scene.play_track(layer, Track::new(Instant::now(), step, places));
            tree.sync(&mut scene, 1.0);
        };

        go(&mut tree, 300.0, Duration::from_secs(8));
        let mut seen = Vec::new();
        for _ in 0..4 {
            seen.push(left_edge(&stage.screenshot(&mut tree, Rgba::WHITE), 400));
            std::thread::sleep(Duration::from_millis(100));
        }
        assert!(seen.windows(2).all(|pair| pair[0] < pair[1]), "{seen:?}");

        go(&mut tree, 350.0, Duration::from_millis(100));
        std::thread::sleep(Duration::from_millis(400));
        let rested = left_edge(&stage.screenshot(&mut tree, Rgba::WHITE), 400);
        assert_eq!(rested, 350, "and it stays at the end");
    }
}
