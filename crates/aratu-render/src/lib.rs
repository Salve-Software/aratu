//! The contract between the shell and a GPU backend, and the pixel tests every backend passes.

#[cfg(feature = "conformance")]
pub mod conformance;

use aratu_scene::{Rect, Rgba, Scene};

/// Drawing area in physical pixels; `scale` is how many of them make up one logical pixel.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Viewport {
    pub width: u32,
    pub height: u32,
    pub scale: f32,
}

impl Viewport {
    /// `clip` in whole pixels and cut to the viewport; `None` when none of it is inside.
    pub fn scissor(&self, clip: Rect) -> Option<[u32; 4]> {
        let edge =
            |value: f32, limit: u32| ((value * self.scale).round().max(0.0) as u32).min(limit);
        let (left, right) = (edge(clip.x, self.width), edge(clip.x + clip.w, self.width));
        let (top, bottom) = (
            edge(clip.y, self.height),
            edge(clip.y + clip.h, self.height),
        );
        (right > left && bottom > top).then_some([left, top, right - left, bottom - top])
    }
}

/// The most slots drawn at once, which numbers of sixteen bits are enough for the vertices of.
pub const SLOTS_A_DRAW: u32 = 4_096;

/// The two triangles of each slot of a draw, for shaders that number four vertices a slot.
pub fn triangles() -> impl Iterator<Item = u16> {
    let slots = 0..SLOTS_A_DRAW as u16;
    slots.flat_map(|slot| [0, 1, 2, 2, 1, 3].map(|corner| 4 * slot + corner))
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

    /// Whether layers on a track go on by themselves between frames, once synced.
    fn plays_tracks(&self) -> bool {
        false
    }

    /// Whether what changes place while the platform moves something can go along with it.
    fn slides(&self) -> bool {
        false
    }

    /// Draws into the drawable from `begin` and returns the number of draw calls.
    fn render(&mut self, clear: Rgba) -> u32;

    /// Lets go of what the GPU holds for the scene, out of sight; the next frame brings it back.
    fn release(&mut self) {}

    fn present(&mut self);
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_scissor_is_whole_pixels_cut_to_the_viewport() {
        let viewport = Viewport {
            width: 100,
            height: 50,
            scale: 2.0,
        };

        assert_eq!(
            viewport.scissor(Rect::new(10.0, 5.0, 20.0, 10.0)),
            Some([20, 10, 40, 20])
        );
        assert_eq!(
            viewport.scissor(Rect::new(-10.0, -10.0, 30.0, 100.0)),
            Some([0, 0, 40, 50])
        );
        assert_eq!(viewport.scissor(Rect::new(60.0, 0.0, 10.0, 10.0)), None);
        assert_eq!(viewport.scissor(Rect::new(10.0, 10.0, 0.0, 10.0)), None);
    }
}
