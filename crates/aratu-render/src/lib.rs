//! The contract between the shell and a GPU backend, and the pixel tests every backend passes.

#[cfg(feature = "conformance")]
pub mod conformance;

use aratu_scene::{Rgba, Scene};

/// Drawing area in physical pixels; `scale` is how many of them make up one logical pixel.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Viewport {
    pub width: u32,
    pub height: u32,
    pub scale: f32,
}

/// What one `sync` sent to the GPU.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct SyncStats {
    pub bytes: u64,
    pub writes: u32,
}

impl SyncStats {
    pub fn add(&mut self, bytes: u64) {
        self.bytes += bytes;
        self.writes += 1;
    }
}

/// Result of asking for the next frame: draw, ask again or wait for the next event.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum FrameStart {
    Ready,
    Retry,
    Skip,
}

/// A backend drawing into a window; the shell calls the steps of a frame in this order.
pub trait WindowRenderer {
    fn resize(&mut self, width: u32, height: u32);

    fn size(&self) -> (u32, u32);

    /// Waits for the next drawable; with vsync, this is where an early frame sleeps.
    fn begin(&mut self) -> FrameStart;

    /// Sends to the GPU only what changed in the scene and leaves it clean.
    fn sync(&mut self, scene: &mut Scene, scale: f32) -> SyncStats;

    /// Draws into the drawable from `begin` and returns the number of draw calls.
    fn render(&mut self, clear: Rgba) -> u32;

    fn present(&mut self);
}
