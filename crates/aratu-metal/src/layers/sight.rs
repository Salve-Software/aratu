//! The part of a layer that is in sight, now and along its track.

use std::time::Instant;

use aratu_scene::{Layer, Placement, Rect};

pub(super) const EVERYWHERE: Rect = Rect::new(-1e9, -1e9, 2e9, 2e9);

pub(super) fn sight_of(layer: &Layer, screen: Rect) -> Option<Rect> {
    let track = layer.track().filter(|track| Instant::now() < track.end());
    let Some(track) = track else {
        return seen_at(&layer.placement(), screen);
    };
    let places = track.places();
    if places.iter().any(|place| place.stretch != [0.0, 0.0]) {
        return Some(EVERYWHERE);
    }
    let seen = places.iter().filter_map(|place| seen_at(place, screen));
    seen.reduce(Rect::union)
}

fn seen_at(place: &Placement, screen: Rect) -> Option<Rect> {
    if place.opacity <= 0.0 {
        return None;
    }
    let through = match place.clip {
        Some(clip) => clip.intersection(screen)?,
        None => screen,
    };
    let seen = place.transform.bounds_before(through)?;
    let [x, y] = place.offset;
    Some(seen.at(seen.x - x, seen.y - y))
}

#[cfg(test)]
mod tests {
    use std::time::Duration;

    use aratu_scene::{Scene, Track, Transform};

    use super::*;

    const SCREEN: Rect = Rect::new(0.0, 0.0, 100.0, 200.0);

    fn seen(place: Placement) -> Option<Rect> {
        let mut scene = Scene::new();
        let layer = scene.push_layer();
        scene[layer].place(place);
        sight_of(&scene[layer], SCREEN)
    }

    #[test]
    fn a_layer_is_seen_through_its_clip_where_it_is() {
        let place = Placement {
            offset: [0.0, -300.0],
            clip: Some(Rect::new(0.0, 50.0, 100.0, 500.0)),
            ..Placement::default()
        };
        assert_eq!(seen(place), Some(Rect::new(0.0, 350.0, 100.0, 150.0)));
        let transform = Transform::around([0.0, 0.0], 0.5, 0.0);
        let small = Placement { transform, ..place };
        assert_eq!(seen(small), Some(Rect::new(0.0, 400.0, 200.0, 300.0)));
        let faded = Placement {
            opacity: 0.0,
            ..place
        };
        assert_eq!(seen(faded), None);
        let clip = Some(Rect::new(0.0, 200.0, 100.0, 50.0));
        assert_eq!(seen(Placement { clip, ..place }), None);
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
        let seen = sight_of(&scene[layer], SCREEN);
        assert_eq!(seen, Some(Rect::new(0.0, 0.0, 100.0, 1_100.0)));
    }
}
