//! The items of a chart in numbers: a row for each place, in order.

use std::rc::Rc;

use crate::calendar::{SHORTEST_MONTH, day_of, days_of, month_of, seconds_of};
use crate::look::Kind;
use crate::order::from_the_least;
use crate::value::Spot;

#[derive(Clone, Copy, Debug, PartialEq)]
pub(crate) enum Unit {
    Days,
    Months,
    Seconds,
    Numbers,
    Names,
}

#[derive(Clone, Debug, Default)]
pub(crate) struct Values {
    own: Vec<f64>,
    from: Vec<f64>,
}

#[derive(Clone, Debug)]
pub(crate) struct Data {
    pub(crate) unit: Unit,
    pub(crate) at: Vec<f64>,
    pub(crate) names: Vec<Rc<str>>,
    pub(crate) series: Vec<Values>,
    pub(crate) band: Option<f64>,
    pub(crate) lowest_and_highest: Option<[f64; 2]>,
    items: Vec<usize>,
    rows: Vec<usize>,
}

impl PartialEq for Data {
    fn eq(&self, other: &Self) -> bool {
        let mut series = self.series.iter().zip(&other.series);
        self.unit == other.unit
            && self.names == other.names
            && self.rows == other.rows
            && are_alike(&self.at, &other.at)
            && self.series.len() == other.series.len()
            && series.all(|(one, other)| are_alike(&one.own, &other.own))
    }
}

fn are_alike(one: &[f64], other: &[f64]) -> bool {
    let is_same = |(one, other): (&f64, &f64)| one.to_bits() == other.to_bits();
    one.len() == other.len() && one.iter().zip(other).all(is_same)
}

impl Values {
    pub(crate) fn own(&self, row: usize) -> f64 {
        self.own[row]
    }

    pub(crate) fn span(&self, row: usize) -> [f64; 2] {
        let from = self.from.get(row).copied().unwrap_or_default();
        [from, from + self.own[row]]
    }

    pub(crate) fn top(&self, row: usize) -> f64 {
        let [_, top] = self.span(row);
        top
    }

    pub(crate) fn is_on_others(&self) -> bool {
        !self.from.is_empty()
    }

    fn put_on(&mut self, tops: &mut [[f64; 2]]) {
        let own = self.own.iter().zip(tops);
        let from = own.map(|(value, tops)| {
            let top = &mut tops[usize::from(*value < 0.0)];
            let from = *top;
            *top += if value.is_nan() { 0.0 } else { *value };
            from
        });
        self.from = from.collect();
    }
}

struct Places {
    unit: Unit,
    at: Vec<f64>,
    names: Vec<Rc<str>>,
}

impl Places {
    fn of(spots: Vec<Spot>, has_bars: bool) -> Self {
        let unit = match spots.first() {
            Some(Spot::Day(_)) => Unit::Days,
            Some(Spot::Moment(_)) => Unit::Seconds,
            Some(Spot::Number(_)) => Unit::Numbers,
            Some(Spot::Name(_)) | None => Unit::Names,
        };
        let mut names: Vec<Rc<str>> = Vec::new();
        let place = |spot| match spot {
            Spot::Day(day) => days_of(day),
            Spot::Moment(moment) => seconds_of(moment),
            Spot::Number(number) => number,
            Spot::Name(name) => {
                let known = names.iter().position(|known| *known == name);
                known.unwrap_or_else(|| {
                    names.push(name);
                    names.len() - 1
                }) as f64
            }
        };
        let at: Vec<f64> = spots.into_iter().map(place).collect();
        let places = Self { unit, at, names };
        if has_bars && unit == Unit::Days {
            places.in_months_if_they_are()
        } else {
            places
        }
    }

    // Months are not as long as each other, and bars are.
    fn in_months_if_they_are(self) -> Self {
        let order = from_the_least(&self.at).into_iter();
        let days: Vec<f64> = order.map(|item| self.at[item]).collect();
        if least_gap(&days).is_none_or(|gap| gap < SHORTEST_MONTH) {
            return self;
        }
        let months = self.at.iter().map(|day| month_of(day_of(*day)));
        Self {
            unit: Unit::Months,
            at: months.collect(),
            ..self
        }
    }
}

fn least_gap(at: &[f64]) -> Option<f64> {
    let gaps = at.windows(2).map(|pair| pair[1] - pair[0]);
    gaps.filter(|gap| *gap > 0.0).min_by(f64::total_cmp)
}

impl Data {
    pub(crate) fn new(
        spots: Vec<Spot>,
        series: Vec<Vec<f64>>,
        kinds: &[Kind],
        is_stacked: bool,
    ) -> Self {
        let has_bars = kinds.contains(&Kind::Bars);
        let Places { unit, at, names } = Places::of(spots, has_bars);
        let has_bands = has_bars || unit == Unit::Names;
        let Rows { at, items, rows } = Rows::new(at, has_bands);
        let values = |(values, kind): (Vec<f64>, &Kind)| Values {
            own: by_row(values, at.len(), &rows, *kind == Kind::Bars),
            from: Vec::new(),
        };
        let mut series: Vec<Values> = series.into_iter().zip(kinds).map(values).collect();
        for kind in [Kind::Area, Kind::Bars].into_iter().filter(|_| is_stacked) {
            let mut tops = vec![[0.0; 2]; at.len()];
            let own = series.iter_mut().zip(kinds);
            own.filter(|(_, own)| **own == kind)
                .for_each(|(values, _)| values.put_on(&mut tops));
        }
        let tops = series.iter();
        let tops = tops.flat_map(|values| (0..at.len()).map(|row| values.top(row)));
        let known = tops.filter(|top| !top.is_nan()).map(|top| [top; 2]);
        let lowest_and_highest = known.reduce(|[low, high], [other_low, other_high]| {
            [low.min(other_low), high.max(other_high)]
        });
        Self {
            unit,
            lowest_and_highest,
            band: has_bands.then(|| least_gap(&at).unwrap_or(1.0)),
            at,
            names,
            series,
            items,
            rows,
        }
    }

    pub(crate) fn len(&self) -> usize {
        self.at.len()
    }

    pub(crate) fn is_known(&self, row: usize) -> bool {
        let mut series = self.series.iter();
        series.any(|values| !values.own(row).is_nan())
    }

    pub(crate) fn is_empty(&self) -> bool {
        self.lowest_and_highest.is_none()
    }

    pub(crate) fn first_item_of(&self, row: usize) -> usize {
        self.items[row]
    }

    pub(crate) fn row_of(&self, item: usize) -> Option<usize> {
        self.rows.get(item).copied()
    }

    pub(crate) fn has_the_unit_and_the_series_of(&self, other: &Self) -> bool {
        self.unit == other.unit && self.series.len() == other.series.len()
    }

    pub(crate) fn row_at_the_place_of(&self, row: usize, of: &Self) -> Option<usize> {
        let at = if self.unit == Unit::Names {
            let name = &of.names[of.at[row] as usize];
            self.names.iter().position(|known| known == name)? as f64
        } else {
            of.at[row]
        };
        let row = self.at.partition_point(|known| *known < at);
        (self.at.get(row) == Some(&at)).then_some(row)
    }

    // From the first to the last, with half a bar on each side.
    pub(crate) fn reach(&self) -> [f64; 2] {
        let known = || self.at.iter().copied().filter(|at| at.is_finite());
        let (Some(first), Some(last)) = (known().next(), known().next_back()) else {
            return [0.0, 1.0];
        };
        let half = match self.band {
            Some(band) => band / 2.0,
            None if first == last => 0.5,
            None => 0.0,
        };
        [first - half, last + half]
    }

    pub(crate) fn nearest_to(&self, place: f64) -> Option<usize> {
        let next = self.at.partition_point(|at| *at < place);
        let before = (0..next).rev().find(|row| self.is_known(*row));
        let after = (next..self.len()).find(|row| self.is_known(*row));
        let away = |row: &usize| (self.at[*row] - place).abs();
        let both = before.into_iter().chain(after);
        both.min_by(|one, other| away(one).total_cmp(&away(other)))
    }
}

struct Rows {
    at: Vec<f64>,
    items: Vec<usize>,
    rows: Vec<usize>,
}

impl Rows {
    fn new(at: Vec<f64>, has_bands: bool) -> Self {
        if at.windows(2).all(|pair| pair[0] < pair[1]) {
            let items: Vec<usize> = (0..at.len()).collect();
            return Self {
                at,
                rows: items.clone(),
                items,
            };
        }
        let mut sorted = Self {
            at: Vec::new(),
            items: Vec::new(),
            rows: vec![0; at.len()],
        };
        for item in from_the_least(&at) {
            let is_there = has_bands && sorted.at.last() == Some(&at[item]);
            if !is_there {
                sorted.at.push(at[item]);
                sorted.items.push(item);
            }
            sorted.rows[item] = sorted.at.len() - 1;
        }
        sorted
    }
}

fn by_row(values: Vec<f64>, count: usize, rows: &[usize], adds_up: bool) -> Vec<f64> {
    let mut own = vec![f64::NAN; count];
    for (value, row) in values.into_iter().zip(rows) {
        let place = &mut own[*row];
        if value.is_finite() {
            let is_added = adds_up && !place.is_nan();
            *place = if is_added { *place + value } else { value };
        }
    }
    own
}

#[cfg(test)]
mod tests {
    use aratu_ui::Date;

    use super::*;
    use crate::calendar::first_day_of;

    fn day(month: u8, day: u8) -> Spot {
        Spot::Day(Date::new(2026, month, day).expect("a day"))
    }

    fn of(kind: Kind, spots: Vec<Spot>, values: &[f64]) -> Data {
        Data::new(spots, vec![values.to_vec()], &[kind], false)
    }

    fn own(data: &Data) -> Vec<f64> {
        (0..data.len()).map(|row| data.series[0].own(row)).collect()
    }

    #[test]
    fn a_day_without_a_bar_leaves_its_room() {
        let days = [1, 2, 5].map(|number| day(3, number)).to_vec();
        let data = of(Kind::Bars, days, &[1.0, 2.0, 3.0]);
        assert_eq!((data.unit, data.band), (Unit::Days, Some(1.0)));
        let [first, last] = data.reach();
        assert_eq!(last - first, 5.0);
    }

    #[test]
    fn months_are_as_far_from_each_other() {
        let months = [1, 2, 3, 5].map(|month| day(month, 1)).to_vec();
        let data = of(Kind::Bars, months.clone(), &[1.0; 4]);
        assert_eq!((data.unit, data.band), (Unit::Months, Some(1.0)));
        assert_eq!(data.at[3] - data.at[0], 4.0);
        let february = Date::new(2026, 2, 1).expect("a day");
        assert_eq!(first_day_of(data.at[1]), february);
        let line = of(Kind::Line, months, &[1.0; 4]);
        assert_eq!((line.unit, line.at[1] - line.at[0]), (Unit::Days, 31.0));
    }

    #[test]
    fn what_is_at_one_place_adds_up_in_bars() {
        let days = [5, 3, 5, 5].map(|number| day(3, number)).to_vec();
        let data = of(Kind::Bars, days.clone(), &[1.0, 2.0, f64::NAN, 4.0]);
        assert_eq!(own(&data), [2.0, 5.0], "the third comes before the fifth");
        assert_eq!([0, 1].map(|row| data.first_item_of(row)), [1, 0]);
        let rows = [0, 2, 9].map(|item| data.row_of(item));
        assert_eq!(rows, [Some(1), Some(1), None]);
        let line = of(Kind::Line, days, &[1.0, 2.0, 3.0, 4.0]);
        assert_eq!(own(&line), [2.0, 1.0, 3.0, 4.0]);
        let names = ["Food", "Rent", "Food"].map(|name| Spot::Name(name.into()));
        let data = of(Kind::Bars, names.to_vec(), &[1.0, 2.0, 3.0]);
        assert_eq!((own(&data), data.names.len()), (vec![4.0, 2.0], 2));
    }

    #[test]
    fn bars_on_each_other_begin_where_the_one_under_them_ends() {
        let numbers = [0.0, 1.0].map(Spot::Number).to_vec();
        let series = vec![vec![1.0, -2.0], vec![f64::NAN, 5.0], vec![4.0, -1.0]];
        let data = Data::new(numbers.clone(), series.clone(), &[Kind::Bars; 3], true);
        let spans = [0, 1].map(|row| [0, 2].map(|at: usize| data.series[at].span(row)));
        assert_eq!(spans[0], [[0.0, 1.0], [1.0, 5.0]]);
        assert_eq!(spans[1], [[0.0, -2.0], [-2.0, -3.0]]);
        assert_eq!(data.series[1].span(1), [0.0, 5.0]);
        let beside = Data::new(numbers, series, &[Kind::Bars; 3], false);
        assert_eq!(beside.series[2].span(0), [0.0, 4.0]);
    }

    #[test]
    fn the_nearest_one_has_a_value() {
        let numbers = [0.0, 1.0, 2.0].map(Spot::Number).to_vec();
        let data = of(Kind::Line, numbers, &[5.0, f64::INFINITY, 7.0]);
        let nearest = [-9.0, 0.9, 1.2, 9.0].map(|place| data.nearest_to(place));
        assert_eq!(nearest, [0, 0, 2, 2].map(Some));
        assert_eq!(data, data.clone(), "also with one that is missing");
        let none = of(Kind::Line, Vec::new(), &[]);
        assert!(none.is_empty() && none.nearest_to(0.0).is_none());
        assert_eq!(none.reach(), [0.0, 1.0]);
    }

    #[test]
    fn a_row_is_known_again_by_its_place_or_its_name() {
        let names = |names: [&str; 2]| {
            let spots = names.map(|name| Spot::Name(name.into()));
            of(Kind::Bars, spots.to_vec(), &[1.0; 2])
        };
        let (before, now) = (names(["Food", "Rent"]), names(["Rent", "Fun"]));
        let rows = [0, 1].map(|row| before.row_at_the_place_of(row, &now));
        assert_eq!(rows, [Some(1), None]);
        let days = |first: u8| {
            of(
                Kind::Bars,
                vec![day(3, first), day(3, first + 1)],
                &[1.0; 2],
            )
        };
        let rows = [0, 1].map(|row| days(4).row_at_the_place_of(row, &days(5)));
        assert_eq!(rows, [Some(1), None]);
    }
}
