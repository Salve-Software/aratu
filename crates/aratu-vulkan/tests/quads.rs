//! Runs the conformance tests on the Vulkan backend, on the real GPU, turned every way.

use aratu_render::conformance::{Shot, Stage};
use aratu_render::{SyncStats, Viewport, conformance_tests};
use aratu_scene::{Rgba, Scene};
use aratu_vulkan::{Error, Gpu, Offscreen, QuadRenderer, Turn};

struct VulkanStage<const TURN: u8> {
    renderer: QuadRenderer,
    target: Offscreen,
    viewport: Viewport,
}

impl<const TURN: u8> VulkanStage<TURN> {
    fn new(width: u32, height: u32, scale: f32) -> Result<Self, Error> {
        let turn = [Turn::None, Turn::Quarter, Turn::Half, Turn::ThreeQuarters][TURN as usize];
        let gpu = Gpu::new()?;
        Ok(Self {
            renderer: QuadRenderer::new(&gpu)?,
            target: Offscreen::new(&gpu, width, height, turn)?,
            viewport: Viewport {
                width,
                height,
                scale,
            },
        })
    }
}

impl<const TURN: u8> Stage for VulkanStage<TURN> {
    const LAYER_BYTES: u64 = 0;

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
        let synced = self.renderer.sync(scene, self.viewport);
        synced.expect("room for the scene")
    }

    fn shoot(&mut self, clear: Rgba) -> Shot {
        let drawn = self.target.draw(&mut self.renderer, clear);
        let pixels = self.target.read(&mut self.renderer);
        Shot {
            draw_calls: drawn.expect("a frame"),
            pixels: pixels.expect("its pixels"),
            width: self.viewport.width,
        }
    }
}

mod upright {
    use super::*;

    conformance_tests!(VulkanStage<0>);
    conformance_tests!(glyphs VulkanStage<0>);
    conformance_tests!(images VulkanStage<0>);
    conformance_tests!(looks VulkanStage<0>);
}

mod turned_a_quarter {
    use super::*;

    conformance_tests!(VulkanStage<1>);
    conformance_tests!(glyphs VulkanStage<1>);
    conformance_tests!(images VulkanStage<1>);
}

mod turned_a_half {
    use super::*;

    conformance_tests!(VulkanStage<2>);
    conformance_tests!(glyphs VulkanStage<2>);
    conformance_tests!(images VulkanStage<2>);
}

mod turned_three_quarters {
    use super::*;

    conformance_tests!(VulkanStage<3>);
    conformance_tests!(glyphs VulkanStage<3>);
    conformance_tests!(images VulkanStage<3>);
}
