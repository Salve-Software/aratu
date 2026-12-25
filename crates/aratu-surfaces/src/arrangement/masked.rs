//! What is seen through a mask is drawn with its shape, so that all of both go in one group. They
//! count as one layer in the place of the mask, as large as what it may show.

use aratu_scene::{LayerId, Placement, Rect};

use super::Arrangement;
use crate::motion::Extent;
use crate::view::{View, pixels_of};

impl Arrangement {
    pub(super) fn add_masked(
        &mut self,
        base: LayerId,
        layers: &[(u32, Placement)],
        view: &View<'_>,
    ) {
        let index = base.index() as u32;
        let place = view.raster.scene().layer(index).place;
        let Some(bounds) = bounds_of_mask(&place, view) else {
            return;
        };
        let areas = layers.iter();
        let areas = areas.map(|(layer, _)| self.content(*layer).area_changed);
        let area_changed: f32 = areas.sum();
        let extent = Extent::of_layer(bounds, area_changed, &place, view);
        let Some(lead) = self.lead_of((index, &place), (bounds, &extent), view) else {
            return;
        };
        self.start_group_unless_last(lead, view);
        for (index, place) in layers {
            let has_content = self.bounds_of(*index, view).is_some();
            if has_content && place.opacity > 0.0 {
                self.motion(*index).place = *place;
                self.join_last_group(*index, view);
            }
        }
    }
}

// In the points of its base.
fn bounds_of_mask(place: &Placement, view: &View<'_>) -> Option<Rect> {
    let [width, height] = view.window.size().map(|side| side as f32 / view.scale());
    let clip = place.clip_rect();
    let clip = clip.unwrap_or(Rect::new(0.0, 0.0, width, height));
    let is_empty = pixels_of(clip, view.scale()).is_empty() || place.opacity <= 0.0;
    let seen = place.transform.bounds_before(clip)?;
    let [x, y] = place.offset;
    (!is_empty).then(|| seen.at(seen.x - x, seen.y - y))
}
