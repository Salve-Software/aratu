//! Runs the conformance tests on the Vulkan backend, in every rotation.

use std::time::Instant;

use aratu_render::conformance::{Screenshot, TestBackend};
use aratu_render::{ChangeTracker, SceneChanges, SyncStats, Viewport, conformance_tests};
use aratu_scene::{Rgba, Scene};
use aratu_vulkan::{Error, Gpu, Offscreen, QuadRenderer, Rotation};

struct VulkanStage<const TURN: u8> {
    renderer: QuadRenderer,
    target: Offscreen,
    viewport: Viewport,
    tracker: ChangeTracker,
    changes: SceneChanges,
}

impl<const TURN: u8> VulkanStage<TURN> {
    fn new(width: u32, height: u32, scale: f32) -> Result<Self, Error> {
        let turn = [
            Rotation::None,
            Rotation::Quarter,
            Rotation::Half,
            Rotation::ThreeQuarters,
        ][TURN as usize];
        let gpu = Gpu::new()?;
        Ok(Self {
            renderer: QuadRenderer::new(&gpu)?,
            target: Offscreen::new(&gpu, width, height, turn)?,
            viewport: Viewport {
                width,
                height,
                scale,
            },
            tracker: ChangeTracker::default(),
            changes: SceneChanges::default(),
        })
    }
}

impl<const TURN: u8> TestBackend for VulkanStage<TURN> {
    fn open(width: u32, height: u32, scale: f32) -> Option<Self> {
        match Self::new(width, height, scale) {
            Ok(stage) => Some(stage),
            Err(error @ (Error::NoDriver(_) | Error::NoDevice)) => {
                eprintln!("skipping GPU test: {error}");
                None
            }
            Err(error) => panic!("{error}"),
        }
    }

    fn sync(&mut self, scene: &mut Scene) -> SyncStats {
        let stats = self
            .tracker
            .collect(scene, self.viewport, Instant::now(), &mut self.changes);
        self.screenshot(Rgba::TRANSPARENT);
        stats
    }

    fn screenshot(&mut self, clear: Rgba) -> Screenshot {
        let drawn = self
            .target
            .draw(&mut self.renderer, clear, &mut self.changes);
        let pixels = self.target.read(&mut self.renderer);
        Screenshot {
            draw_calls: drawn.expect("a frame"),
            pixels: pixels.expect("its pixels"),
            width: self.viewport.width,
        }
    }

    fn set_hole(&mut self, view: u32, open: bool) {
        self.renderer.set_hole(view, open);
    }
}

mod upright {
    use super::*;

    conformance_tests!(VulkanStage<0>);
    conformance_tests!(glyphs VulkanStage<0>);
    conformance_tests!(images VulkanStage<0>);
    conformance_tests!(clips VulkanStage<0>);
    conformance_tests!(masks VulkanStage<0>);
    conformance_tests!(uneven VulkanStage<0>);
    conformance_tests!(looks VulkanStage<0>);
    conformance_tests!(holes VulkanStage<0>);
}

mod turned_a_quarter {
    use super::*;

    conformance_tests!(VulkanStage<1>);
    conformance_tests!(glyphs VulkanStage<1>);
    conformance_tests!(images VulkanStage<1>);
    conformance_tests!(clips VulkanStage<1>);
    conformance_tests!(masks VulkanStage<1>);
}

mod turned_a_half {
    use super::*;

    conformance_tests!(VulkanStage<2>);
    conformance_tests!(glyphs VulkanStage<2>);
    conformance_tests!(images VulkanStage<2>);
    conformance_tests!(clips VulkanStage<2>);
    conformance_tests!(masks VulkanStage<2>);
}

mod turned_three_quarters {
    use super::*;

    conformance_tests!(VulkanStage<3>);
    conformance_tests!(glyphs VulkanStage<3>);
    conformance_tests!(images VulkanStage<3>);
    conformance_tests!(clips VulkanStage<3>);
    conformance_tests!(masks VulkanStage<3>);
}
