//! What is drawn of the data, and how.

use aratu_ui::{Rgba, number};

use crate::colors;
use crate::names::Of;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Kind {
    Line,
    Area,
    Bars,
}

pub(crate) struct Series {
    pub(crate) name: String,
    pub(crate) kind: Kind,
    pub(crate) color: Option<Box<dyn Fn() -> Rgba>>,
}

pub(crate) struct Level {
    pub(crate) name: String,
    pub(crate) value: Box<dyn Fn() -> f32>,
}

#[derive(Default)]
pub(crate) struct Look {
    pub(crate) series: Vec<Series>,
    pub(crate) levels: Vec<Level>,
    pub(crate) is_stacked: bool,
    pub(crate) is_smooth: bool,
    pub(crate) write: Option<Box<dyn Fn(f64) -> String>>,
}

impl Look {
    pub(crate) fn kinds(&self) -> impl Iterator<Item = Kind> {
        self.series.iter().map(|series| series.kind)
    }

    pub(crate) fn has(&self, wanted: Kind) -> bool {
        self.kinds().any(|kind| kind == wanted)
    }

    pub(crate) fn name(&self, of: Of) -> &str {
        match of {
            Of::Series(at) => &self.series[at].name,
            Of::Level(at) => &self.levels[at].name,
        }
    }

    pub(crate) fn color(&self, series: usize) -> Rgba {
        match &self.series[series].color {
            Some(color) => color(),
            None => colors::nth(series),
        }
    }

    pub(crate) fn written(&self, value: f64) -> String {
        match &self.write {
            Some(write) => write(value),
            None => written_plainly(value),
        }
    }

    pub(crate) fn written_on_the_scale(&self, value: f64, decimals: u8) -> String {
        match &self.write {
            Some(write) => write(value),
            None => number(value, decimals),
        }
    }
}

pub(crate) fn written_plainly(value: f64) -> String {
    let is_whole_at = |decimals: &u8| {
        let moved = value * 10.0_f64.powi((*decimals).into());
        (moved - moved.round()).abs() < 1e-6 * moved.abs().max(1.0)
    };
    number(value, (0..2).find(is_whole_at).unwrap_or(2))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_value_has_the_decimals_that_it_needs() {
        let look = Look::default();
        let written = [8_430.0, 1.5, 0.126, 1.0 / 3.0].map(|value| look.written(value));
        assert_eq!(written, ["8,430", "1.5", "0.13", "0.33"]);
        assert_eq!(look.written_on_the_scale(2.0, 1), "2.0");
    }
}
