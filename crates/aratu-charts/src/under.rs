//! What stands under a chart: as many places as have room beside each other, or names in two lines.

use crate::layout::Asked;
use crate::places::{Label, Way, ways};
use crate::scales::Scales;

const BETWEEN: f32 = 8.0;
const NARROWEST: f32 = 12.0;
const MOST_OF_THE_WIDTH_FOR_THE_LAST: f32 = 0.25;

#[derive(Default)]
pub(crate) struct Under {
    pub(crate) labels: Vec<Label>,
    pub(crate) way: Option<Way>,
    pub(crate) widest_name: Option<f32>,
}

// In the middle of its place, but no part of it past the edges.
pub(crate) fn left_of(middle: f32, width: f32, whole: f32) -> f32 {
    (middle - width / 2.0).min(whole - width).max(0.0)
}

impl Under {
    pub(crate) fn new(asked: &Asked, scales: &Scales) -> Self {
        let most = (scales.plot.w / NARROWEST).max(1.0) as usize;
        let widest_name = widest_in_two_lines(asked, scales);
        let ways = ways(asked.data, scales.reach, most).into_iter();
        let mut written = ways.map(|way| Self {
            labels: way.labels(asked.data, scales.reach),
            way: Some(way),
            widest_name,
        });
        let has_room =
            |under: &Self| widest_name.is_some() || under.is_apart_from_each_other(asked, scales);
        written.find(has_room).unwrap_or_default()
    }

    fn is_apart_from_each_other(&self, asked: &Asked, scales: &Scales) -> bool {
        let ends = self.labels.iter().map(|label| {
            let width = asked.width_of(&label.text);
            let left = left_of(scales.x(label.at), width, asked.size[0]);
            [left, left + width]
        });
        let ends: Vec<[f32; 2]> = ends.collect();
        let gap = |one: [f32; 2], other: [f32; 2]| (other[0] - one[1]).max(one[0] - other[1]);
        let mut pairs = ends.windows(2);
        pairs.all(|pair| gap(pair[0], pair[1]) >= BETWEEN)
    }
}

fn widest_in_two_lines(asked: &Asked, scales: &Scales) -> Option<f32> {
    let (names, row) = (asked.data.names.all(), asked.row());
    let room = scales.width_of(1.0) - BETWEEN;
    let is_narrow = |text: &str| asked.width_of(text) <= room;
    let has_two_lines = |name: &str| {
        let [_, height] = (asked.measure_in_lines_of)(name, Some(room));
        name.split_whitespace().all(is_narrow) && height < 2.5 * row
    };
    let has_long = names.iter().any(|name| !is_narrow(name));
    (has_long && names.iter().all(|name| has_two_lines(name))).then_some(room)
}

pub(crate) fn leave_room_for_the_last(asked: &Asked, scales: &mut Scales, places: &[Label]) {
    let Some(last) = places.last() else {
        return;
    };
    let (half, middle) = (asked.width_of(&last.text) / 2.0, scales.x(last.at));
    let past = if scales.is_mirrored {
        half - middle
    } else {
        middle + half - asked.size[0]
    };
    let past = past.clamp(0.0, scales.plot.w * MOST_OF_THE_WIDTH_FOR_THE_LAST);
    scales.plot.w -= past;
    if scales.is_mirrored {
        scales.plot.x += past;
    }
}
