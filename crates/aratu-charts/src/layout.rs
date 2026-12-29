//! Where everything of a chart is: the marks, and what is written around them.

use aratu_ui::Rect;

use crate::data::Data;
use crate::look::Look;
use crate::names::{Name, Of, above, at_ends};
use crate::places::{Label, Way};
use crate::scales::Scales;
use crate::side::Side;
use crate::under::{Under, leave_room_for_the_last};

pub(crate) const GAP: f32 = 6.0;
const MOST_OF_THE_WIDTH_FOR_NAMES: f32 = 0.3;
const HALF_OF_A_LINE: f32 = 2.0;

pub(crate) struct Asked<'a> {
    pub(crate) size: [f32; 2],
    pub(crate) is_mirrored: bool,
    pub(crate) data: &'a Data,
    pub(crate) look: &'a Look,
    pub(crate) levels: &'a [f64],
    pub(crate) length_in_sight: Option<f64>,
    pub(crate) measure_in_lines_of: &'a dyn Fn(&str, Option<f32>) -> [f32; 2],
}

#[derive(Clone, Debug, PartialEq)]
pub(crate) struct Layout {
    pub(crate) width: f32,
    pub(crate) scales: Scales,
    pub(crate) length: f64,
    pub(crate) values: Vec<Label>,
    pub(crate) places: Vec<Label>,
    pub(crate) widest_name: Option<f32>,
    pub(crate) way_of_what_goes_on: Option<Way>,
    pub(crate) under: f32,
    pub(crate) names: Vec<Name>,
}

impl Asked<'_> {
    pub(crate) fn width_of(&self, text: &str) -> f32 {
        (self.measure_in_lines_of)(text, None)[0]
    }

    pub(crate) fn row(&self) -> f32 {
        (self.measure_in_lines_of)("0", None)[1]
    }
}

impl Layout {
    pub(crate) fn new(asked: &Asked) -> Self {
        let look = asked.look;
        let series = (0..look.series.len()).filter(|_| look.series.len() > 1);
        let levels = (0..asked.levels.len()).map(Of::Level);
        let all = series.map(Of::Series).chain(levels);
        let (with_no_end, others): (Vec<Of>, Vec<Of>) = all.partition(|of| asked.has_no_end(*of));
        let widths = others.iter().map(|of| asked.width_of(look.name(*of)));
        let widest = widths.fold(0.0, f32::max);
        if widest <= asked.size[0] * MOST_OF_THE_WIDTH_FOR_NAMES {
            let mut layout = Self::with_names_above(asked, &with_no_end, widest);
            if let Some(names) = at_ends(asked, &others, &layout.scales) {
                layout.names.extend(names);
                return layout;
            }
        }
        let all: Vec<Of> = with_no_end.into_iter().chain(others).collect();
        Self::with_names_above(asked, &all, 0.0)
    }

    fn with_names_above(asked: &Asked, names: &[Of], room_at_ends: f32) -> Self {
        let ([width, height], row) = (asked.size, asked.row());
        let (names, rows) = above(asked, names);
        let over = if rows > 0 {
            rows as f32 * row + GAP
        } else {
            0.0
        };
        let (top, under) = (over + row / 2.0, row / 2.0 + 2.0);
        let room = (height - top - row - under).max(1.0);
        let mut side = Side::new(asked, room);
        let at_ends = if room_at_ends > 0.0 {
            room_at_ends + GAP
        } else {
            HALF_OF_A_LINE
        };
        let left = if asked.is_mirrored {
            at_ends
        } else {
            side.width
        };
        let [first, last] = asked.data.reach();
        let length = asked.length_in_sight.unwrap_or(last - first);
        let mut scales = Scales {
            plot: Rect::new(left, top, (width - side.width - at_ends).max(1.0), room),
            reach: [last - length, last],
            range: side.range,
            is_mirrored: asked.is_mirrored,
        };
        let Under {
            labels: places,
            way,
            widest_name,
        } = Under::new(asked, &scales);
        let way_of_what_goes_on = way.filter(|_| asked.length_in_sight.is_some());
        if widest_name.is_some() {
            scales.plot.h = (room - row).max(1.0);
        } else if way_of_what_goes_on.is_none() {
            leave_room_for_the_last(asked, &mut scales, &places);
        }
        side.leave_out_what_has_no_room(scales.plot.h, row);
        Self {
            width,
            scales,
            length,
            values: side.labels,
            places,
            widest_name,
            way_of_what_goes_on,
            under,
            names,
        }
    }
}

#[cfg(test)]
mod tests;
