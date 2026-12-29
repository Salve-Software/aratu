//! What a frame is looked at through: the window, and when the next frame may come.

use std::time::Instant;

use aratu_raster::{Area, Raster};
use aratu_scene::{Placement, Rect, Rgba};

// Where a track takes a layer: with the next frame, soon after it and at its end.
pub(crate) type Ahead = Option<[Placement; 3]>;

pub(crate) struct View<'a> {
    pub(crate) raster: &'a Raster,
    pub(crate) window: Area,
    pub(crate) near: Area,
    pub(crate) now: Instant,
    pub(crate) next_frame_at: Instant,
    pub(crate) soon: Instant,
    pub(crate) can_scale: bool,
    pub(crate) clear: Rgba,
}

pub(crate) fn pixels_of(clip: Rect, scale: f32) -> Area {
    let edge = |side: f32| (side * scale).round() as i32;
    Area {
        across: edge(clip.x)..edge(clip.x + clip.w),
        down: edge(clip.y)..edge(clip.y + clip.h),
    }
}

impl View<'_> {
    pub(crate) fn scale(&self) -> f32 {
        self.raster.scale()
    }

    pub(crate) fn reached(&self, bounds: Rect, place: &Placement) -> Area {
        self.raster.area_reached(bounds, place)
    }

    pub(crate) fn shown(&self, bounds: Rect, place: &Placement) -> Area {
        let reached = self.reached(bounds, place);
        match self.clip_of(place) {
            Some(clip) => reached.within(&clip),
            None => reached,
        }
    }

    pub(crate) fn clip_of(&self, place: &Placement) -> Option<Area> {
        let clip = place.clip_rect()?;
        Some(pixels_of(clip, self.scale()))
    }

    pub(crate) fn has_in_sight(&self, area: &Area) -> bool {
        !area.within(&self.window).is_empty()
    }

    pub(crate) fn ahead(&self, index: u32) -> Ahead {
        let track = self.raster.scene().layer(index).track.as_ref()?;
        Some([
            track.at(self.next_frame_at),
            track.at(self.soon),
            track.last(),
        ])
    }
}
