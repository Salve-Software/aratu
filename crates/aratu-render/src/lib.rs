//! The renderer every GPU backend shares, what it asks of the GPU's API, the contract with the
//! shell and the pixel tests that all of them pass.

mod blocks;
mod changes;
#[cfg(feature = "conformance")]
pub mod conformance;
mod gpu;
mod looks;
mod renderer;
mod staging;

use std::ops::Range;

use aratu_scene::{Placement, Rect, Rgba, Scene};

pub use blocks::{Blocks, Part};
pub use changes::{AtlasChange, Changes, LayerChange, RunChange, StoreChange, Told};
pub use gpu::{Gpu, LayerConstants, Pass, Shader, Texels};
pub use looks::{Look, Looks, Start};
pub use renderer::{Renderer, SceneRenderer};
pub use staging::Staging;

/// Drawing area in physical pixels; `scale` is how many of them make up one logical pixel.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Viewport {
    pub width: u32,
    pub height: u32,
    pub scale: f32,
}

impl Viewport {
    /// How wide and tall it is in logical pixels.
    pub fn points(&self) -> [f32; 2] {
        [self.width, self.height].map(|side| side as f32 / self.scale)
    }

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

    /// What a layer placed there shows inside a scissor, and a pixel around, in its own points.
    pub fn sight(&self, scissor: [u32; 4], place: &Placement) -> Rect {
        let [x, y, width, height] = scissor.map(|side| side as f32);
        let seen = [x - 1.0, y - 1.0, width + 2.0, height + 2.0].map(|side| side / self.scale);
        let [x, y, w, h] = seen;
        let seen = (place.transform.bounds_before(Rect { x, y, w, h })).unwrap_or_default();
        seen.at(seen.x - place.offset[0], seen.y - place.offset[1])
    }
}

/// The most quads drawn at once, which numbers of sixteen bits are enough for the vertices of.
pub const QUADS_A_DRAW: u32 = 4_096;

/// The two triangles of each quad of a draw, for shaders that number four vertices a quad.
pub fn triangles() -> impl Iterator<Item = u16> {
    let quads = 0..QUADS_A_DRAW as u16;
    quads.flat_map(|quad| [0, 1, 2, 2, 1, 3].map(|corner| 4 * quad + corner))
}

/// The draws a run of slots takes, of so many quads each: the first vertex and how many indices.
pub fn draws(slots: Range<u32>, quads: u32) -> impl Iterator<Item = (i32, u32)> {
    let most = QUADS_A_DRAW / quads;
    let end = slots.end;
    slots.step_by(most as usize).map(move |first| {
        let count = (end - first).min(most);
        ((4 * quads * first) as i32, 6 * quads * count)
    })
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

    /// Lets go of what only frames in a row need, as none came for a while. Asks for one more, by
    /// `true`, when the scene can be shown from then on with less.
    fn rest(&mut self) -> bool {
        false
    }

    /// Lets go of what the GPU holds for the scene, out of sight; the next frame brings it back.
    fn release(&mut self) {}

    fn present(&mut self);
}

#[cfg(test)]
mod tests {
    use aratu_scene::Transform;

    use super::*;

    #[test]
    fn a_layer_shows_what_its_place_brings_into_the_scissor() {
        let viewport = Viewport {
            width: 100,
            height: 200,
            scale: 2.0,
        };
        let mut place = Placement {
            offset: [0.0, -300.0],
            ..Default::default()
        };
        let whole = [0, 0, 100, 200];
        assert_eq!(
            viewport.sight(whole, &place),
            Rect::new(-0.5, 299.5, 51.0, 101.0)
        );
        place.transform = Transform::around([0.0, 0.0], 0.5, 0.0);
        assert_eq!(
            viewport.sight(whole, &place),
            Rect::new(-1.0, 299.0, 102.0, 202.0)
        );
        place.transform = Transform::around([0.0, 0.0], 0.0, 0.0);
        assert_eq!(viewport.sight(whole, &place).w, 0.0, "it shows nothing");
    }

    #[test]
    fn a_long_run_takes_a_draw_for_as_many_quads_as_there_are_indices_for() {
        let of = |slots, quads| draws(slots, quads).collect::<Vec<_>>();
        assert_eq!(of(3..10, 1), [(12, 42)]);
        assert_eq!(of(0..5_000, 1), [(0, 24_576), (16_384, 904 * 6)]);
        assert_eq!(of(2..1_030, 4), [(32, 24_576), (16_416, 4 * 24)]);
        assert_eq!(of(7..7, 1), []);
        assert_eq!(triangles().count(), 24_576);
        assert_eq!(triangles().max(), Some(4 * QUADS_A_DRAW as u16 - 1));
    }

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
