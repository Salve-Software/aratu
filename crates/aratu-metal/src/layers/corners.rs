//! The layers that cut along the round corners of a clip, inside of the one that cuts along its box.
//! Core Animation rounds the corners that a layer has, all by one radius. So a corner that is in
//! part out of sight is of a layer that goes on there, and those of another box take one more.

use std::time::Instant;

use aratu_scene::{Clip, Corners, Layer, Placement, Radii, Rect, RoundCorner};
use objc2::rc::Retained;
use objc2_core_foundation::CGRect;
use objc2_quartz_core::CALayer;

use super::nodes::bounds_of;
use super::placement::to_point;
use crate::rounding::{self, Rounding};
use crate::slide;
use crate::tracks::{self, Timing};

const WAYS_TO_SPLIT: [&[Corners]; 4] = [
    &[Corners::ALL],
    &[Corners::TOP, Corners::BOTTOM],
    &[Corners::LEFT, Corners::RIGHT],
    &[
        Corners::TOP_LEFT,
        Corners::TOP_RIGHT,
        Corners::BOTTOM_LEFT,
        Corners::BOTTOM_RIGHT,
    ],
];
const TOLERANCE_IN_RADII: f32 = 0.01;

pub(crate) trait Window {
    fn layer(&self) -> Retained<CALayer>;

    // What is in it has the coordinates of what it is in, wherever it goes.
    fn show(&self, part: CGRect);
}

impl Window for Retained<CALayer> {
    fn layer(&self) -> Retained<CALayer> {
        self.clone()
    }

    fn show(&self, part: CGRect) {
        self.setPosition(part.origin);
        self.setBounds(part);
    }
}

#[derive(Clone, Copy, Debug, Default, PartialEq)]
struct RoundBox {
    rect: Rect,
    radius: f32,
}

#[derive(Clone, Copy, Debug, Default)]
struct KnownSides {
    radius: Option<f32>,
    left: Option<f32>,
    top: Option<f32>,
    right: Option<f32>,
    bottom: Option<f32>,
}

struct Rounder<W> {
    window: W,
    corners: Corners,
    shown: RoundBox,
    is_playing: bool,
}

pub(crate) struct CornerLayers<W>(Vec<Rounder<W>>);

fn agrees(known: &mut Option<f32>, value: f32, radius: f32) -> bool {
    let known = known.get_or_insert(value);
    (*known - value).abs() <= TOLERANCE_IN_RADII * radius
}

impl KnownSides {
    fn of(corners: Corners, clip: &Clip) -> Option<Self> {
        let mut known = Self::default();
        let mut round = clip.round_corners();
        let are_of_one_box = round.all(|it| !corners.contains(it.corner) || known.add(it));
        are_of_one_box.then_some(known)
    }

    fn add(&mut self, round: RoundCorner) -> bool {
        let RoundCorner { center, radius, .. } = round;
        let (across, x) = if Corners::RIGHT.contains(round.corner) {
            (&mut self.right, center[0] + radius)
        } else {
            (&mut self.left, center[0] - radius)
        };
        let (down, y) = if Corners::BOTTOM.contains(round.corner) {
            (&mut self.bottom, center[1] + radius)
        } else {
            (&mut self.top, center[1] - radius)
        };
        let has_sides = agrees(across, x, radius) && agrees(down, y, radius);
        has_sides && agrees(&mut self.radius, radius, radius)
    }

    fn box_from_corner_of(&self, clip: Rect, radius: f32) -> RoundBox {
        let radius = self.radius.unwrap_or(radius);
        let out_of_sight = 2.0 * radius;
        let left = self.left.map_or(-out_of_sight, |left| left - clip.x);
        let top = self.top.map_or(-out_of_sight, |top| top - clip.y);
        let right = self
            .right
            .map_or(clip.w + out_of_sight, |right| right - clip.x);
        let bottom = self
            .bottom
            .map_or(clip.h + out_of_sight, |bottom| bottom - clip.y);
        let rect = Rect::new(left, top, right - left, bottom - top);
        RoundBox { rect, radius }
    }
}

fn way_to_split(clips: &[Clip]) -> &'static [Corners] {
    let is_one_box = |group: &Corners| {
        let mut clips = clips.iter();
        clips.all(|clip| KnownSides::of(*group, clip).is_some())
    };
    let mut ways = WAYS_TO_SPLIT.into_iter();
    let found = ways.find(|way| way.iter().all(is_one_box));
    found.unwrap_or(WAYS_TO_SPLIT[3])
}

fn window_of(rect: Rect) -> CGRect {
    CGRect {
        origin: to_point([rect.x, rect.y]),
        ..bounds_of(rect)
    }
}

impl<W: Window> Rounder<W> {
    fn round(&mut self, corners: Corners, now: RoundBox) {
        let before = std::mem::replace(&mut self.shown, now);
        let rounding = |corners: Corners, it: RoundBox| {
            Rounding::new(Radii::all(it.radius).only(corners), it.rect)
        };
        let layer = self.window.layer();
        let was = rounding(self.corners, before);
        rounding::set_corner_radius(&layer, was, rounding(corners, now));
        self.corners = corners;
        if (before.radius > 0.0) != (now.radius > 0.0) {
            layer.setMasksToBounds(now.radius > 0.0);
        }
        if before.rect != now.rect {
            self.window.show(window_of(now.rect));
            slide::rect_changed(&layer, before.rect, now.rect);
        }
    }

    fn cut(&mut self, corners: Corners, clips: &[Clip], timing: Option<Timing>) {
        let round = clips.iter().flat_map(Clip::round_corners);
        let round = round.filter(|it| corners.contains(it.corner));
        let radius = round.map(|it| it.radius).fold(0.0, f32::max);
        let at = |clip: &Clip| {
            let known = KnownSides::of(corners, clip).unwrap_or_default();
            known.box_from_corner_of(clip.rect, radius)
        };
        self.round(corners, clips.last().map(at).unwrap_or_default());
        self.stop();
        if let Some(timing) = timing {
            self.is_playing = true;
            let boxes: Vec<RoundBox> = clips.iter().map(at).collect();
            let windows: Vec<CGRect> = boxes.iter().map(|it| window_of(it.rect)).collect();
            let radii: Vec<f64> = boxes.iter().map(|it| f64::from(it.radius)).collect();
            let layer = self.window.layer();
            tracks::play_windows(&layer, &windows, timing);
            tracks::play_radii(&layer, &radii, timing);
        }
    }

    fn stop(&mut self) {
        if std::mem::take(&mut self.is_playing) {
            tracks::stop(&self.window.layer());
        }
    }
}

impl<W> Default for CornerLayers<W> {
    fn default() -> Self {
        Self(Vec::new())
    }
}

impl<W: Window> CornerLayers<W> {
    pub(crate) fn innermost(&self) -> Option<&W> {
        self.0.last().map(|rounder| &rounder.window)
    }

    pub(crate) fn follow(
        &mut self,
        layer: &Layer,
        scale: f32,
        insert: impl FnMut(Option<&W>) -> W,
    ) {
        let clip = |place: &Placement| place.clip.unwrap_or_default();
        let track = layer.track().filter(|track| !track.is_over(Instant::now()));
        let track = track.filter(|track| track.places().iter().any(Placement::has_round_clip));
        if let Some(track) = track {
            let clips: Vec<Clip> = track.places().iter().map(clip).collect();
            self.cut(&clips, Some(Timing::of(track, scale)), insert);
        } else {
            self.cut(&[clip(&layer.placement())], None, insert);
        }
    }

    // The last of the clips stays. `insert` puts one more around the content, in the innermost there is.
    pub(crate) fn cut(
        &mut self,
        clips: &[Clip],
        timing: Option<Timing>,
        mut insert: impl FnMut(Option<&W>) -> W,
    ) {
        let round = clips.iter().map(Clip::corners);
        let round = round.fold(Corners::NONE, |all, corners| all | corners);
        let mut used = 0;
        if round != Corners::NONE {
            let groups = way_to_split(clips).iter().map(|group| *group & round);
            for corners in groups.filter(|group| *group != Corners::NONE) {
                if used == self.0.len() {
                    let window = insert(self.innermost());
                    self.0.push(Rounder {
                        window,
                        corners: Corners::ALL,
                        shown: RoundBox::default(),
                        is_playing: false,
                    });
                }
                self.0[used].cut(corners, clips, timing);
                used += 1;
            }
        }
        for rounder in &mut self.0[used..] {
            rounder.stop();
            let shown = RoundBox {
                radius: 0.0,
                ..rounder.shown
            };
            rounder.round(rounder.corners, shown);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const CARD: Rect = Rect::new(10.0, 20.0, 100.0, 60.0);

    fn card() -> Clip {
        Clip::rounded(CARD, Radii::all(8.0))
    }

    fn whole_box_of(clip: &Clip) -> Rect {
        let known = KnownSides::of(Corners::ALL, clip).expect("one box");
        let RoundBox { rect, radius } = known.box_from_corner_of(clip.rect, 0.0);
        assert_eq!(radius, 8.0);
        let place = rect.at(rect.x + clip.rect.x, rect.y + clip.rect.y);
        let whole = |side: f32| (side * 8.0).round() / 8.0;
        Rect::new(
            whole(place.x),
            whole(place.y),
            whole(place.w),
            whole(place.h),
        )
    }

    #[test]
    fn corners_are_of_as_few_boxes_as_there_are() {
        let view = Clip::from(Rect::new(0.0, 23.0, 104.0, 500.0));
        let clips = [card(), card().within(&view)];
        assert_eq!(way_to_split(&clips), [Corners::ALL]);
        let sheet = Clip::rounded(
            Rect::new(10.0, 30.0, 100.0, 400.0),
            Radii::all(16.0).only(Corners::TOP),
        );
        let split = way_to_split(&[card().within(&sheet)]);
        assert_eq!(split, [Corners::TOP, Corners::BOTTOM]);
    }

    #[test]
    fn a_box_goes_on_where_its_corners_are_out_of_sight() {
        assert_eq!(whole_box_of(&card()), CARD);
        let in_part = Clip::from(Rect::new(0.0, 23.0, 104.0, 500.0));
        assert_eq!(whole_box_of(&card().within(&in_part)), CARD);
        let top = Clip::from(Rect::new(0.0, 0.0, 300.0, 50.0));
        let without_bottom = Rect { h: 46.0, ..CARD };
        assert_eq!(whole_box_of(&card().within(&top)), without_bottom);
    }
}
