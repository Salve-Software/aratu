//! The names of lines at their ends, or of all in rows above the chart.

use crate::layout::{Asked, GAP};
use crate::look::Kind;
use crate::order::from_the_least;
use crate::scales::Scales;

pub(crate) const MARK: f32 = 10.0;
const BETWEEN: f32 = 14.0;
const MOST_OF_A_ROW_ASIDE: f32 = 0.75;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Of {
    Series(usize),
    Level(usize),
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub(crate) struct Name {
    pub(crate) of: Of,
    pub(crate) x: f32,
    pub(crate) middle: f32,
    pub(crate) has_mark: bool,
}

impl Asked<'_> {
    pub(crate) fn has_no_end(&self, of: Of) -> bool {
        let goes_on = self.length_in_sight.is_some();
        matches!(of, Of::Series(at) if goes_on || self.look.series[at].kind == Kind::Bars)
    }

    fn value_at_the_end(&self, of: Of) -> Option<f64> {
        let value = match of {
            Of::Level(at) => self.levels[at],
            Of::Series(at) => {
                let values = &self.data.series[at];
                let [from, top] = values.span(self.data.len().checked_sub(1)?);
                if values.is_on_others() {
                    f64::midpoint(from, top)
                } else {
                    top
                }
            }
        };
        value.is_finite().then_some(value)
    }
}

// Each as near to its end as the others let it, and nothing if one would be too far from it.
pub(crate) fn at_ends(asked: &Asked, all: &[Of], scales: &Scales) -> Option<Vec<Name>> {
    let (row, plot) = (asked.row(), scales.plot);
    let ends = all
        .iter()
        .map(|of| Some((*of, scales.y(asked.value_at_the_end(*of)?))));
    let ends: Vec<(Of, f32)> = ends.collect::<Option<_>>()?;
    let heights: Vec<f64> = ends.iter().map(|(_, end)| f64::from(*end)).collect();
    let order = from_the_least(&heights);
    let mut middles: Vec<f32> = order.iter().map(|at| ends[*at].1).collect();
    for at in 1..middles.len() {
        middles[at] = middles[at].max(middles[at - 1] + row);
    }
    let mut lowest = plot.y + plot.h;
    for middle in middles.iter_mut().rev() {
        *middle = middle.min(lowest);
        lowest = *middle - row;
    }
    let x = if scales.is_mirrored {
        plot.x - GAP
    } else {
        plot.x + plot.w + GAP
    };
    let names = order.into_iter().zip(middles).map(|(at, middle)| {
        let (of, end) = ends[at];
        let is_near = (middle - end).abs() <= row * MOST_OF_A_ROW_ASIDE;
        is_near.then_some(Name {
            of,
            x,
            middle,
            has_mark: false,
        })
    });
    names.collect()
}

pub(crate) fn above(asked: &Asked, all: &[Of]) -> (Vec<Name>, usize) {
    let ([width, _], row) = (asked.size, asked.row());
    let (mut from, mut rows, mut names) = (0.0, usize::from(!all.is_empty()), Vec::new());
    for of in all {
        let own = MARK + GAP + asked.width_of(asked.look.name(*of));
        if from > 0.0 && from + own > width {
            (from, rows) = (0.0, rows + 1);
        }
        names.push(Name {
            of: *of,
            x: if asked.is_mirrored {
                width - from
            } else {
                from
            },
            middle: (rows as f32 - 0.5) * row,
            has_mark: true,
        });
        from += own + BETWEEN;
    }
    (names, rows)
}
