//! The bars, beside each other or on each other.

use std::f32::consts::{FRAC_PI_2, PI};

use aratu_ui::canvas::Path;

use crate::look::Kind;
use crate::marks::Marks;
use crate::shown::Shown;

const PART_OF_THEIR_PLACE: f32 = 0.72;
const WIDEST: f32 = 40.0;
const BETWEEN: f32 = 2.0;
const NARROWEST_WITH_ROOM: f32 = 4.0;
const ROUNDING: f32 = 4.0;

pub(crate) struct Bars<'a> {
    marks: &'a Marks<'a>,
    kinds: Vec<Kind>,
    is_stacked: bool,
    side_by_side: Vec<usize>,
    gap: f32,
    width: f32,
}

impl<'a> Bars<'a> {
    pub(crate) fn new(marks: &'a Marks<'a>, kinds: Vec<Kind>, is_stacked: bool) -> Self {
        let bars = (0..kinds.len()).filter(|at| kinds[*at] == Kind::Bars && !is_stacked);
        let side_by_side: Vec<usize> = bars.collect();
        let Shown { data, scales, .. } = marks.shown;
        let place = scales.width_of(data.band.unwrap_or(1.0));
        let each = place / side_by_side.len().max(1) as f32;
        let has_room = each >= NARROWEST_WITH_ROOM;
        let gap = if has_room && side_by_side.len() > 1 {
            BETWEEN
        } else {
            0.0
        };
        let part = if has_room { PART_OF_THEIR_PLACE } else { 1.0 };
        Self {
            marks,
            kinds,
            is_stacked,
            side_by_side,
            gap,
            width: (each * part - gap).min(WIDEST),
        }
    }

    fn start_from_the_middle(&self, series: usize) -> f32 {
        let mut before = self
            .side_by_side
            .iter()
            .take_while(|at| **at != series)
            .count();
        let count = self.side_by_side.len().max(1);
        if self.marks.shown.scales.is_mirrored {
            before = count - 1 - before;
        }
        let each = self.width + self.gap;
        before as f32 * each - (count as f32 * each - self.gap) / 2.0
    }

    fn has_none_on_it(&self, series: usize, row: usize) -> bool {
        let own = |series: usize| self.marks.shown.data.series[series].own(row);
        let is_up = own(series) >= 0.0;
        let is_on_it = |other: usize| {
            if is_up {
                own(other) > 0.0
            } else {
                own(other) < 0.0
            }
        };
        let mut after = (series + 1..self.kinds.len()).filter(|at| self.kinds[*at] == Kind::Bars);
        !self.is_stacked || !after.any(is_on_it)
    }

    pub(crate) fn of(&self, series: usize) -> Path {
        if self.width < self.marks.width_of_a_column {
            return self.marks.area(series);
        }
        let Shown { data, scales, .. } = self.marks.shown;
        let start = self.start_from_the_middle(series);
        let mut path = Path::new();
        for row in self.marks.rows_in_sight() {
            let span = self.marks.shown.span(series, row);
            let [from, to] = span.map(|value| scales.y(value));
            let height = (from - to).abs();
            if to.is_nan() || height == 0.0 {
                continue;
            }
            let sides = [scales.x(data.at[row]) + start, self.width];
            if self.has_none_on_it(series, row) {
                let radius = ROUNDING.min(self.width / 2.0).min(height);
                add_bar(&mut path, sides, [from, to], radius);
            } else {
                let gap = BETWEEN.min(height / 2.0).copysign(from - to);
                add_bar(&mut path, sides, [from, to + gap], 0.0);
            }
        }
        path
    }
}

fn add_bar(path: &mut Path, [x, width]: [f32; 2], [from, to]: [f32; 2], radius: f32) {
    let right = x + width;
    path.move_to([x, from]);
    if radius < 0.5 {
        path.line_to([x, to]).line_to([right, to]);
    } else {
        let quarter = FRAC_PI_2.copysign(from - to);
        let middle = to + radius.copysign(from - to);
        path.arc_to([x + radius, middle], radius, PI, quarter);
        path.arc_to([right - radius, middle], radius, -quarter, quarter);
    }
    path.line_to([right, from]).close();
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::marks::tests::{data, marks, scales};
    use crate::scales::Scales;

    #[test]
    fn bars_lie_beside_each_other_about_the_middle_of_their_place() {
        let data = data(vec![vec![1.0; 2], vec![2.0; 2]], Kind::Bars);
        let starts = |is_mirrored: bool| {
            let scales = Scales {
                is_mirrored,
                ..scales(&data, 2.0)
            };
            let shown = Shown::at_rest(&data, scales);
            let marks = marks(&shown);
            let bars = Bars::new(&marks, vec![Kind::Bars; 2], false);
            assert_eq!(bars.width, 16.0);
            [0, 1].map(|series| bars.start_from_the_middle(series))
        };
        assert_eq!([starts(false), starts(true)], [[-17.0, 1.0], [1.0, -17.0]]);
    }

    #[test]
    fn many_bars_touch_and_more_are_one_shape() {
        let bars = |count: usize| {
            let data = data(vec![vec![1.0; count]], Kind::Bars);
            let shown = Shown::at_rest(&data, scales(&data, 1.0));
            let marks = marks(&shown);
            let bars = Bars::new(&marks, vec![Kind::Bars], false);
            let bounds = bars.of(0).bounds();
            (bars.width, [bounds.x, bounds.w].map(f32::round))
        };
        assert_eq!(bars(50), (2.0, [0.0, 100.0]));
        let (width, across) = bars(1_000);
        assert!(width < 0.5 && across == [0.0, 100.0], "{width}, {across:?}");
    }

    #[test]
    fn a_bar_under_zero_goes_down() {
        let data = data(vec![vec![-1.0, 1.0]], Kind::Bars);
        let both = Scales {
            range: [-1.0, 1.0],
            ..scales(&data, 1.0)
        };
        let shown = Shown::at_rest(&data, both);
        let marks = marks(&shown);
        let bounds = Bars::new(&marks, vec![Kind::Bars], false).of(0).bounds();
        assert_eq!([bounds.y, bounds.h].map(f32::round), [0.0, 100.0]);
    }
}
