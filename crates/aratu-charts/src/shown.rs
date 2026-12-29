//! A chart at one moment, with its values where they are or on their way there.

use crate::data::Data;
use crate::scales::Scales;

pub(crate) type Span = [f64; 2];

pub(crate) struct Shown<'a> {
    pub(crate) data: &'a Data,
    pub(crate) scales: Scales,
    pub(crate) levels: Vec<f64>,
    pub(crate) from: Option<(&'a [Vec<Span>], f64)>,
    pub(crate) part_that_came: Option<f64>,
}

impl<'a> Shown<'a> {
    pub(crate) fn at_rest(data: &'a Data, scales: Scales) -> Self {
        Self {
            data,
            scales,
            levels: Vec::new(),
            from: None,
            part_that_came: None,
        }
    }

    pub(crate) fn span(&self, series: usize, row: usize) -> Span {
        let to = self.data.series[series].span(row);
        let Some((from, part)) = self.from else {
            return to;
        };
        let from = from[series][row];
        [0, 1].map(|end| from[end] + (to[end] - from[end]) * part)
    }
}

#[cfg(test)]
mod tests {
    use aratu_ui::Rect;

    use super::*;
    use crate::look::Kind;
    use crate::value::Spot;

    #[test]
    fn values_go_from_where_they_were() {
        let data = Data::new(
            vec![Spot::Number(0.0)],
            vec![vec![4.0]],
            &[Kind::Bars],
            false,
        );
        let scales = Scales {
            plot: Rect::new(0.0, 0.0, 100.0, 100.0),
            reach: data.reach(),
            range: [0.0, 4.0],
            is_mirrored: false,
        };
        let rests = Shown::at_rest(&data, scales);
        assert_eq!(rests.span(0, 0), [0.0, 4.0]);
        let from = vec![vec![[0.0, 2.0]]];
        let goes = Shown {
            from: Some((&from, 0.5)),
            ..rests
        };
        assert_eq!(goes.span(0, 0), [0.0, 3.0]);
    }
}
