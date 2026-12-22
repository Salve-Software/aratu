//! The area where a box receives input, computed ahead of the touch.

use std::time::Instant;

use crate::{Hit, Placement, Rect, Scene};

const MAX_EXCLUDED: usize = 16;

/// The area where a box is hit: its visible rectangle, minus the boxes on top of it.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct HitArea {
    pub rect: Rect,
    pub excluded: Vec<Rect>,
}

impl HitArea {
    /// Returns whether a point hits the box.
    pub fn contains(&self, x: f32, y: f32) -> bool {
        self.rect.contains(x, y) && !self.excluded.iter().any(|over| over.contains(x, y))
    }
}

fn intersection(one: Rect, other: Rect) -> Option<Rect> {
    let (left, top) = (one.x.max(other.x), one.y.max(other.y));
    let right = (one.x + one.w).min(other.x + other.w);
    let bottom = (one.y + one.h).min(other.y + other.h);
    let is_some = right > left && bottom > top;
    is_some.then(|| Rect::new(left, top, right - left, bottom - top))
}

fn around(one: Rect, other: Rect) -> Rect {
    let (left, top) = (one.x.min(other.x), one.y.min(other.y));
    let right = (one.x + one.w).max(other.x + other.w);
    let bottom = (one.y + one.h).max(other.y + other.h);
    Rect::new(left, top, right - left, bottom - top)
}

fn visible_bounds(place: &Placement, rect: Rect) -> Option<Rect> {
    let ([dx, dy], [wider, taller]) = (place.offset, place.stretch);
    let there = Rect::new(rect.x + dx, rect.y + dy, rect.w + wider, rect.h + taller);
    let there = place.transform.bounds(there);
    intersection(there, place.clip.unwrap_or(there)).filter(|_| place.opacity > 0.0)
}

impl Scene {
    /// Returns the hit area of a box; `None` when it is hidden or moving along a track.
    pub fn hit_area(&self, of: Hit) -> Option<HitArea> {
        let now = Instant::now();
        let depth = self.order.iter().position(|id| *id == of.layer)?;
        let own = &self[of.layer];
        let slot = own.quads.slot(of.quad)?;
        let [place] = own.placements_from(now) else {
            return None;
        };
        let seen = visible_bounds(place, own.quads.rects()[slot]).filter(|_| own.hit_testable())?;
        let mut excluded = Vec::new();
        for (above, id) in self.order[depth..].iter().enumerate() {
            let layer = &self[*id];
            if !layer.hit_testable() {
                continue;
            }
            let places = layer.placements_from(now);
            let boxes = layer.quads.rects().iter().zip(layer.quads.styles());
            for (over, style) in boxes.skip(if above == 0 { slot + 1 } else { 0 }) {
                if style.is_shadow() {
                    continue;
                }
                let goes = places
                    .iter()
                    .filter_map(|place| visible_bounds(place, *over));
                match goes
                    .reduce(around)
                    .and_then(|over| intersection(over, seen))
                {
                    Some(over) if over == seen => return None,
                    Some(over) => excluded.push(over),
                    None => {}
                }
            }
        }
        if excluded.len() > MAX_EXCLUDED {
            excluded = excluded.into_iter().reduce(around).into_iter().collect();
        }
        Some(HitArea {
            rect: seen,
            excluded,
        })
    }
}

#[cfg(test)]
mod tests {
    use std::time::Duration;

    use super::*;
    use crate::{LayerId, QuadStyle, Rgba, Track, Transform};

    const PAINT: QuadStyle = QuadStyle::fill(Rgba::rgb(20, 40, 60));

    fn put(scene: &mut Scene, layer: LayerId, rect: Rect) -> Hit {
        let quad = scene[layer].quads.insert(rect, PAINT);
        Hit { layer, quad }
    }

    #[test]
    fn a_box_is_reached_where_it_shows_and_nothing_is_over_it() {
        let mut scene = Scene::new();
        let (below, own, above) = (scene.push_layer(), scene.push_layer(), scene.push_layer());
        put(&mut scene, below, Rect::new(0.0, 0.0, 200.0, 200.0));
        put(&mut scene, own, Rect::new(0.0, 0.0, 200.0, 200.0));
        let page = put(&mut scene, own, Rect::new(10.0, 10.0, 100.0, 100.0));
        let whole = Rect::new(10.0, 10.0, 100.0, 100.0);
        let open = scene.hit_area(page).expect("nothing hides it");
        assert_eq!((open.rect, open.excluded), (whole, vec![]));

        put(&mut scene, own, Rect::new(100.0, 100.0, 50.0, 50.0));
        let sheet = put(&mut scene, above, Rect::new(0.0, 60.0, 200.0, 140.0));
        put(&mut scene, above, Rect::new(120.0, 0.0, 10.0, 10.0));
        let open = scene.hit_area(page).expect("part of it");
        assert_eq!(open.rect, whole);
        let over = vec![
            Rect::new(100.0, 100.0, 10.0, 10.0),
            Rect::new(10.0, 60.0, 100.0, 50.0),
        ];
        assert_eq!(open.excluded, over, "each as it covers the box");

        scene[above].set_offset([0.0, -60.0]);
        assert_eq!(scene.hit_area(page), None, "hidden by the sheet");
        scene[above].set_hit_testable(false);
        assert!(
            scene.hit_area(page).is_some(),
            "touches go through the sheet"
        );
        scene[above].set_hit_testable(true);
        scene[above].quads.remove(sheet.quad);
        assert!(scene.hit_area(page).is_some());
    }

    #[test]
    fn a_box_is_reached_as_its_clip_cuts_it_and_not_once_it_left() {
        let mut scene = Scene::new();
        let layer = scene.push_layer();
        let page = put(&mut scene, layer, Rect::new(0.0, 0.0, 100.0, 100.0));
        scene[layer].set_clip(Some(Rect::new(0.0, 50.0, 80.0, 500.0)));
        let open = scene.hit_area(page).expect("part of it");
        assert_eq!(open.rect, Rect::new(0.0, 50.0, 80.0, 50.0));
        scene[layer].set_offset([0.0, -60.0]);
        assert_eq!(scene.hit_area(page), None, "all of it is cut");
        scene[layer].set_offset([0.0, 0.0]);
        scene[layer].quads.remove(page.quad);
        assert_eq!(scene.hit_area(page), None, "it is no more");
    }

    #[test]
    fn a_box_on_a_track_hides_all_that_it_goes_over_until_it_is_there() {
        let mut scene = Scene::new();
        let (own, above) = (scene.push_layer(), scene.push_layer());
        let page = put(&mut scene, own, Rect::new(0.0, 0.0, 100.0, 100.0));
        put(&mut scene, above, Rect::new(0.0, 0.0, 100.0, 40.0));
        let at = |y| Placement {
            offset: [0.0, y],
            ..Placement::default()
        };
        let step = Duration::from_secs(1);
        let (now, comes) = (Instant::now(), vec![at(100.0), at(50.0), at(60.0)]);
        scene.play_track(above, Track::new(now, step, comes.clone()));
        let open = scene.hit_area(page).expect("above the sheet");
        assert_eq!(open.excluded, [Rect::new(0.0, 50.0, 100.0, 50.0)]);
        scene.play_track(
            above,
            Track::new(now.checked_sub(9 * step).unwrap(), step, comes.clone()),
        );
        let open = scene.hit_area(page).expect("above the sheet");
        assert_eq!(open.excluded, [Rect::new(0.0, 60.0, 100.0, 40.0)]);
        scene.play_track(own, Track::new(now, step, comes));
        assert_eq!(scene.hit_area(page), None, "on its way itself");
    }

    #[test]
    fn many_boxes_over_another_count_as_all_that_is_around_them() {
        let mut scene = Scene::new();
        let layer = scene.push_layer();
        let page = put(&mut scene, layer, Rect::new(0.0, 0.0, 400.0, 400.0));
        for at in 0..40 {
            let at = 5.0 * at as f32;
            put(&mut scene, layer, Rect::new(50.0 + at, 100.0, 4.0, 20.0));
        }
        let open = scene.hit_area(page).expect("around them");
        assert_eq!(open.excluded, [Rect::new(50.0, 100.0, 199.0, 20.0)]);
    }

    struct Random(u32);

    impl Random {
        fn below(&mut self, end: u32) -> u32 {
            self.0 ^= self.0 << 13;
            self.0 ^= self.0 >> 17;
            self.0 ^= self.0 << 5;
            self.0 % end
        }

        fn rect(&mut self) -> Rect {
            let mut side = |least: u32, end: u32| (least + self.below(end)) as f32;
            Rect::new(side(0, 80), side(0, 80), side(4, 50), side(4, 50))
        }
    }

    #[test]
    fn no_point_in_the_reach_of_a_box_hits_another() {
        let mut random = Random(0x9e37_79b9);
        let mut found = 0;
        for _ in 0..300 {
            let mut scene = Scene::new();
            let mut boxes = Vec::new();
            for _ in 0..=random.below(4) {
                let layer = scene.push_layer();
                for _ in 0..random.below(4) {
                    let rect = random.rect();
                    boxes.push(put(&mut scene, layer, rect));
                }
                scene[layer].set_offset([random.below(20) as f32, random.below(20) as f32]);
                if random.below(3) == 0 {
                    let clip = random.rect();
                    scene[layer].set_clip(Some(clip));
                }
                scene[layer].set_hit_testable(random.below(5) > 0);
                if random.below(4) == 0 {
                    let turn = Transform::around([60.0, 60.0], 1.2, 0.3);
                    scene[layer].set_transform(turn);
                }
            }
            let upright = scene.layers().iter().all(|of| of.transform().is_identity());
            for (at, hit) in boxes.iter().enumerate() {
                let own = scene[hit.layer].transform().is_identity();
                let open = scene.hit_area(*hit).filter(|_| own);
                for _ in 0..200 {
                    let (x, y) = (
                        random.below(150) as f32 + 0.5,
                        random.below(150) as f32 + 0.5,
                    );
                    let hits = scene.hit_test(x, y) == Some(*hit);
                    let reached = open.as_ref().is_some_and(|open| open.contains(x, y));
                    assert!(hits || !reached, "box {at} at {x}, {y}");
                    assert!(reached || !hits || !upright, "box {at} at {x}, {y}");
                    found += usize::from(reached);
                }
            }
        }
        assert!(found > 2_000, "{found} points looked at");
    }
}
