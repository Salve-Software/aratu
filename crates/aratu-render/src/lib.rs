//! The renderer shared by every GPU backend, and the interface with the shell.

mod blocks;
mod box_plan;
mod changes;
#[cfg(feature = "conformance")]
pub mod conformance;
mod gpu;
mod mirror;
mod page_bounds;
mod renderer;
mod staging;

use std::ops::Range;

use aratu_scene::{Placement, Rect, Rgba, Scene};

pub use blocks::{Allocation, BlockAllocator};
pub use box_plan::{BoxPlan, BoxShader, FrameBackdrop};
pub use changes::{
    AtlasChange, ChangeTracker, ImageChange, LayerChange, RunChange, SceneChanges, StoreChange,
};
pub use gpu::{Arcs, Blend, Gpu, LayerConstants, Pass, Shader, TexelFormat};
pub use mirror::{AtlasMirror, Columns, LayerMirror, SceneMirror, SlotChange, SlotStyle};
pub use page_bounds::PageBounds;
pub use renderer::{Renderer, SceneRenderer};
pub use staging::Staging;

/// The drawing area in physical pixels; `scale` is the number of them per logical pixel.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Viewport {
    pub width: u32,
    pub height: u32,
    pub scale: f32,
}

impl Viewport {
    /// Returns the size in logical pixels.
    pub fn logical_size(&self) -> [f32; 2] {
        [self.width, self.height].map(|side| side as f32 / self.scale)
    }

    /// Converts a clip to whole pixels inside the viewport; `None` when nothing is left.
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

    /// Returns the part of a layer visible through a scissor, one pixel larger, in the layer's
    /// coordinates.
    pub fn visible_rect(&self, scissor: [u32; 4], place: &Placement) -> Rect {
        let [x, y, width, height] = scissor.map(|side| side as f32);
        let seen = [x - 1.0, y - 1.0, width + 2.0, height + 2.0].map(|side| side / self.scale);
        let [x, y, w, h] = seen;
        let seen = (place.transform.bounds_before(Rect { x, y, w, h })).unwrap_or_default();
        seen.at(seen.x - place.offset[0], seen.y - place.offset[1])
    }
}

/// The most quads whose vertices a 16-bit index can address.
pub const MAX_QUADS_PER_DRAW: u32 = 4_096;

/// Returns the indices of two triangles per quad, for one draw call.
pub fn quad_indices() -> impl Iterator<Item = u16> {
    let quads = 0..MAX_QUADS_PER_DRAW as u16;
    quads.flat_map(|quad| [0, 1, 2, 2, 1, 3].map(|corner| 4 * quad + corner))
}

/// Splits a run of slots into draw calls of up to `quads`; returns the base vertex and index count
/// of each.
pub fn draw_calls(slots: Range<u32>, quads: u32) -> impl Iterator<Item = (i32, u32)> {
    let most = MAX_QUADS_PER_DRAW / quads;
    let end = slots.end;
    slots.step_by(most as usize).map(move |first| {
        let count = (end - first).min(most);
        ((4 * quads * first) as i32, 6 * quads * count)
    })
}

/// What a `sync` uploaded.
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

/// The result of asking for the next frame: draw, ask again, or wait for the next event.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum FrameStart {
    Ready,
    Retry,
    Skip,
}

/// A backend that draws in a window. The shell calls the steps of a frame in this order.
pub trait WindowRenderer {
    fn resize(&mut self, width: u32, height: u32);

    fn size(&self) -> (u32, u32);

    /// Waits for the next drawable; with vsync, an early frame blocks here.
    fn begin_frame(&mut self) -> FrameStart;

    /// Uploads what changed in the scene and marks it clean.
    fn sync(&mut self, scene: &mut Scene, scale: f32) -> SyncStats;

    /// Returns whether layers on a track keep moving between frames.
    fn plays_tracks(&self) -> bool {
        false
    }

    /// Returns whether it needs another frame, to prepare what may come in sight.
    fn wants_frame(&self) -> bool {
        false
    }

    /// Returns whether layout changes can be animated along with the platform's keyboard.
    fn follows_animations(&self) -> bool {
        false
    }

    /// Draws into the drawable from `begin` and returns the number of draw calls.
    fn render(&mut self, clear: Rgba) -> u32;

    /// Frees what only consecutive frames need. Returns `true` to ask for one more frame, after
    /// which the scene is shown with less memory.
    fn enter_idle(&mut self) -> bool {
        false
    }

    /// Frees the GPU memory of a scene that is out of sight; the next frame uploads it again.
    fn free_memory(&mut self) {}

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
            viewport.visible_rect(whole, &place),
            Rect::new(-0.5, 299.5, 51.0, 101.0)
        );
        place.transform = Transform::around([0.0, 0.0], 0.5, 0.0);
        assert_eq!(
            viewport.visible_rect(whole, &place),
            Rect::new(-1.0, 299.0, 102.0, 202.0)
        );
        place.transform = Transform::around([0.0, 0.0], 0.0, 0.0);
        assert_eq!(
            viewport.visible_rect(whole, &place).w,
            0.0,
            "it shows nothing"
        );
    }

    #[test]
    fn a_long_run_takes_a_draw_for_as_many_quads_as_there_are_indices_for() {
        let of = |slots, quads| draw_calls(slots, quads).collect::<Vec<_>>();
        assert_eq!(of(3..10, 1), [(12, 42)]);
        assert_eq!(of(0..5_000, 1), [(0, 24_576), (16_384, 904 * 6)]);
        assert_eq!(of(2..1_030, 4), [(32, 24_576), (16_416, 4 * 24)]);
        assert_eq!(of(7..7, 1), []);
        assert_eq!(quad_indices().count(), 24_576);
        assert_eq!(
            quad_indices().max(),
            Some(4 * MAX_QUADS_PER_DRAW as u16 - 1)
        );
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
