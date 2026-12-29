//! What of a layer is in sight, now and along its track.

use std::time::Instant;

use aratu_scene::{Layer, Placement, Rect};
use objc2_core_foundation::CGSize;
use objc2_quartz_core::CALayer;

use super::nodes::{is_empty, stretched};

pub(super) const EVERYWHERE: Rect = Rect::new(-1e9, -1e9, 2e9, 2e9);
// A layer with more slots than this may be anywhere, as looking at each would take longer.
const MAX_SLOTS_LOOKED_AT: usize = 256;

#[derive(Clone, Copy, PartialEq)]
pub(crate) struct Screen {
    pub(super) rect: Rect,
    pub(super) now: Instant,
}

pub(super) fn overlap(a: Rect, b: Rect) -> bool {
    a.x < b.x + b.w && b.x < a.x + a.w && a.y < b.y + b.h && b.y < a.y + a.h
}

pub(super) fn widened(rect: Rect, [aside, up]: [f32; 2]) -> Rect {
    Rect::new(
        rect.x - aside,
        rect.y - up,
        rect.w + 2.0 * aside,
        rect.h + 2.0 * up,
    )
}

pub(super) fn holds(outer: Rect, inner: Rect) -> bool {
    let is_after = outer.x <= inner.x && outer.y <= inner.y;
    is_after && inner.x + inner.w <= outer.x + outer.w && inner.y + inner.h <= outer.y + outer.h
}

pub(super) fn is_transparent(layer: &Layer, now: Instant) -> bool {
    let places = layer.placements_from(now);
    places.iter().all(|place| place.opacity <= 0.0)
}

impl Screen {
    pub(super) fn of(root: &CALayer) -> Self {
        let CGSize { width, height } = root.bounds().size;
        let rect = if width > 0.0 && height > 0.0 {
            Rect::new(0.0, 0.0, width as f32, height as f32)
        } else {
            EVERYWHERE
        };
        let now = Instant::now();
        Self { rect, now }
    }

    // In the coordinates of the layer, with this many screens more on each side.
    pub(super) fn part_of(&self, layer: &Layer, around: f32) -> Option<Rect> {
        let places = layer.placements_from(self.now);
        let stretches = |place: &Placement| place.stretch != [0.0, 0.0];
        if places.len() > 1 && places.iter().any(stretches) {
            return Some(EVERYWHERE);
        }
        let seen = places
            .iter()
            .filter_map(|place| self.part_at(place, around));
        seen.reduce(Rect::union)
    }

    fn part_at(&self, place: &Placement, around: f32) -> Option<Rect> {
        let more = [around * self.rect.w, around * self.rect.h];
        let screen = widened(self.rect, more);
        let through = match place.clip_rect() {
            Some(clip) => widened(clip, more).intersection(screen)?,
            None => screen,
        };
        let seen = place.transform.bounds_before(through)?;
        let [x, y] = place.offset;
        Some(seen.at(seen.x - x, seen.y - y))
    }
}

pub(super) fn content_of(layer: &Layer) -> Rect {
    let Layer {
        quads,
        pictures,
        glyphs,
        ..
    } = layer;
    if quads.slots() + pictures.slots() + glyphs.slots() > MAX_SLOTS_LOOKED_AT {
        return EVERYWHERE;
    }
    let boxes = quads.rects().iter().zip(quads.styles());
    let boxes = boxes.map(|(rect, style)| (*rect, style.shadow_margin()));
    let others = pictures.rects().iter().chain(glyphs.rects());
    let all = boxes.chain(others.map(|rect| (*rect, 0.0)));
    let filled = all.filter(|(rect, _)| !is_empty(*rect));
    let areas = filled.map(|(rect, margin)| widened(rect, [margin; 2]));
    let room = layer.shapes().map(|shapes| shapes.room);
    let room = room.map(|[width, height]| Rect::new(0.0, 0.0, width, height));
    areas.chain(room).reduce(Rect::union).unwrap_or_default()
}

pub(super) fn is_content_in(content: Rect, layer: &Layer, area: Rect) -> bool {
    overlap(stretched(content, layer.stretch()), area)
}

#[cfg(test)]
mod tests {
    use std::time::Duration;

    use aratu_scene::{Scene, Track, Transform};

    use super::*;

    fn seen(place: Placement, around: f32) -> Option<Rect> {
        let mut scene = Scene::new();
        let layer = scene.push_layer();
        scene[layer].place(place);
        screen().part_of(&scene[layer], around)
    }

    fn screen() -> Screen {
        Screen {
            rect: Rect::new(0.0, 0.0, 100.0, 200.0),
            now: Instant::now(),
        }
    }

    #[test]
    fn a_layer_is_seen_through_its_clip_where_it_is() {
        let place = Placement {
            offset: [0.0, -300.0],
            clip: Some(Rect::new(0.0, 50.0, 100.0, 500.0).into()),
            ..Placement::default()
        };
        assert_eq!(seen(place, 0.0), Some(Rect::new(0.0, 350.0, 100.0, 150.0)));
        let transform = Transform::around([0.0, 0.0], 0.5, 0.0);
        let small = Placement { transform, ..place };
        assert_eq!(seen(small, 0.0), Some(Rect::new(0.0, 400.0, 200.0, 300.0)));
        let clip = Some(Rect::new(0.0, 200.0, 100.0, 50.0).into());
        assert_eq!(seen(Placement { clip, ..place }, 0.0), None);
    }

    #[test]
    fn a_page_beside_the_screen_is_within_a_screen_of_it() {
        let place = Placement {
            offset: [100.0, 0.0],
            clip: Some(Rect::new(100.0, 0.0, 100.0, 200.0).into()),
            ..Placement::default()
        };
        assert_eq!(seen(place, 0.0), None);
        let near = seen(place, 1.0).expect("a part of it");
        let page = Rect::new(0.0, 0.0, 100.0, 200.0);
        assert_eq!(near.union(page), near, "all of the page");
    }

    #[test]
    fn a_layer_on_its_way_is_seen_at_all_the_places_it_goes_through() {
        let mut scene = Scene::new();
        let layer = scene.push_layer();
        let places = [0.0, -400.0, -900.0].map(|y| Placement {
            offset: [0.0, y],
            ..Placement::default()
        });
        let track = Track::new(Instant::now(), Duration::from_secs(5), places);
        scene.play_track(layer, track);
        let seen = screen().part_of(&scene[layer], 0.0);
        assert_eq!(seen, Some(Rect::new(0.0, 0.0, 100.0, 1_100.0)));
    }
}
