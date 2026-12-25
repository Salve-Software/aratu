//! The position of a native view in the window, in whole pixels.

use aratu_render::Viewport;
use aratu_scene::{NativeViewFrame, Placement, Rect};

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub(crate) struct ViewPlacement {
    pub(crate) size: [i32; 2],
    pub(crate) source_crop: [i32; 4],
    pub(crate) dest_frame: [i32; 4],
}

fn pixels(value: f32) -> i32 {
    value.round() as i32
}

impl ViewPlacement {
    pub(crate) fn new(view: &NativeViewFrame, place: &Placement, viewport: Viewport) -> Self {
        let Rect { x, y, w, h } = view.rect;
        let scale = viewport.scale;
        let size = [w, h].map(|side| pixels(side * scale).max(0));
        let nowhere = Self {
            size,
            ..Self::default()
        };
        let [left, top] = place.offset;
        let whole = Rect::new(x + left, y + top, w, h);
        let there = place.transform.bounds(whole);
        let sides = |rect: Rect| {
            let Rect { x, y, w, h } = rect;
            [x, y, x + w, y + h].map(|side| pixels(side * scale))
        };
        let there = sides(there);
        let window = [0, 0, viewport.width as i32, viewport.height as i32];
        let clip = place.clip_rect().map_or(window, sides);
        let seen = [
            there[0].max(clip[0]).max(window[0]),
            there[1].max(clip[1]).max(window[1]),
            there[2].min(clip[2]).min(window[2]),
            there[3].min(clip[3]).min(window[3]),
        ];
        let (wide, tall) = (there[2] - there[0], there[3] - there[1]);
        let is_seen = seen[2] > seen[0] && seen[3] > seen[1] && place.opacity > 0.0;
        if !is_seen || wide == 0 || tall == 0 {
            return nowhere;
        }
        let across = |at: i32| pixels((at - there[0]) as f32 * size[0] as f32 / wide as f32);
        let down = |at: i32| pixels((at - there[1]) as f32 * size[1] as f32 / tall as f32);
        Self {
            size,
            source_crop: [
                across(seen[0]),
                down(seen[1]),
                across(seen[2]),
                down(seen[3]),
            ],
            dest_frame: seen,
        }
    }
}

#[cfg(test)]
mod tests {
    use aratu_scene::{QuadStyle, Transform};

    use super::*;

    const VIEWPORT: Viewport = Viewport {
        width: 400,
        height: 800,
        scale: 2.0,
    };

    fn view(rect: Rect) -> NativeViewFrame {
        NativeViewFrame {
            number: 0,
            slot: 0,
            rect,
            style: QuadStyle::default(),
        }
    }

    #[test]
    fn a_view_goes_where_its_layer_has_it_in_pixels() {
        let view = view(Rect::new(10.0, 20.0, 100.0, 50.0));
        let place = Placement {
            offset: [5.0, -4.0],
            ..Placement::default()
        };
        let placement = ViewPlacement::new(&view, &place, VIEWPORT);
        assert_eq!(placement.size, [200, 100]);
        assert_eq!(placement.source_crop, [0, 0, 200, 100], "all of it");
        assert_eq!(placement.dest_frame, [30, 32, 230, 132]);
    }

    #[test]
    fn what_is_cut_of_a_view_is_left_out_where_it_is_cut() {
        let view = view(Rect::new(0.0, 0.0, 100.0, 100.0));
        let place = Placement {
            offset: [-30.0, 40.0],
            clip: Some(Rect::new(0.0, 60.0, 200.0, 50.0).into()),
            ..Placement::default()
        };
        let placement = ViewPlacement::new(&view, &place, VIEWPORT);
        assert_eq!(placement.dest_frame, [0, 120, 140, 220]);
        assert_eq!(placement.source_crop, [60, 40, 200, 140]);
    }

    #[test]
    fn a_view_that_grows_is_as_large_as_it_was_and_shown_larger() {
        let view = view(Rect::new(50.0, 50.0, 50.0, 50.0));
        let place = Placement {
            transform: Transform::around([75.0, 75.0], 2.0, 0.0),
            clip: Some(Rect::new(0.0, 0.0, 75.0, 400.0).into()),
            ..Placement::default()
        };
        let placement = ViewPlacement::new(&view, &place, VIEWPORT);
        assert_eq!(placement.size, [100, 100]);
        assert_eq!(placement.dest_frame, [50, 50, 150, 250]);
        assert_eq!(placement.source_crop, [0, 0, 50, 100], "its left half");
    }

    #[test]
    fn a_view_out_of_sight_or_faded_out_keeps_its_size_and_shows_nothing() {
        let view = view(Rect::new(0.0, 0.0, 10.0, 10.0));
        let away = Placement {
            offset: [0.0, 900.0],
            ..Placement::default()
        };
        let faded = Placement {
            opacity: 0.0,
            ..Placement::default()
        };
        for place in [away, faded] {
            let placement = ViewPlacement::new(&view, &place, VIEWPORT);
            assert_eq!(
                (placement.size, placement.source_crop, placement.dest_frame),
                ([20; 2], [0; 4], [0; 4])
            );
        }
    }
}
